//! The clock of an assistant run (`ai.run`, ADR 0199–0201), for whoever
//! enforces its deadline: the daemon, or a panel driving the run.

use std::pin::Pin;
use std::time::Duration;

use norte_proto::methods::AiRunEvent;
use tokio::time::{Instant, Sleep};

/// The longest one command of a run keeps it waiting (ADR 0201): the run
/// tool's ten-minute timeout, the grace to kill its group twice, and a
/// margin. A run's clock stops under it while the command runs.
pub const AI_COMMAND_CEILING: Duration = Duration::from_secs(600 + 2 * 2 + 5);

/// What the run waits on while its clock is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    /// The reader, over a card.
    Ask,
    /// One of its commands.
    Command,
}

/// A run's clock. A question stops it under `ask_max`; a command running
/// is not the provider stalling either, and stops it under
/// [`AI_COMMAND_CEILING`]. The command over, or the question answered, it
/// goes on with what was left. An answer resumes a QUESTION only: the
/// command a "yes" let start may be under way by the time the answer is
/// seen, and resuming then would put that command on the run's own clock.
///
/// ```
/// use std::time::Duration;
/// use norte_client::ai_clock::{AI_COMMAND_CEILING, RunClock};
/// use norte_proto::TaskId;
/// use norte_proto::methods::AiRunEvent;
///
/// let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
/// rt.block_on(async {
///     let deadline = tokio::time::sleep(Duration::from_secs(10));
///     tokio::pin!(deadline);
///     let mut clock = RunClock::default();
///     let started = AiRunEvent::CommandStarted {
///         step: 1, task: TaskId::new(7), line: "sleep 60".into(), sandboxed: true,
///     };
///     clock.on_events(&[started], Duration::from_secs(30), deadline.as_mut());
///     assert!(clock.is_paused(), "stopped while it runs");
///     let left = deadline.deadline() - tokio::time::Instant::now();
///     assert!(left > Duration::from_mins(10) && left <= AI_COMMAND_CEILING);
///     let done = AiRunEvent::CommandDone { step: 1, exit: Some(0), killed: None };
///     clock.on_events(&[done], Duration::from_secs(30), deadline.as_mut());
///     assert!(!clock.is_paused(), "running again");
/// });
/// ```
#[derive(Debug, Default)]
pub struct RunClock {
    /// What was left of the run's time when it stopped, and why it did.
    paused: Option<(Duration, Wait)>,
}

impl RunClock {
    /// What a batch of the run's events does to the clock, every event in
    /// order.
    pub fn on_events(
        &mut self,
        events: &[AiRunEvent],
        ask_max: Duration,
        mut deadline: Pin<&mut Sleep>,
    ) {
        for e in events {
            let (wait, ceiling) = match e {
                AiRunEvent::Ask { .. } => (Wait::Ask, ask_max),
                AiRunEvent::CommandStarted { .. } => (Wait::Command, AI_COMMAND_CEILING),
                AiRunEvent::CommandDone { .. } => {
                    if let Some((left, Wait::Command)) = self.paused {
                        self.paused = None;
                        deadline.as_mut().reset(Instant::now() + left);
                    }
                    continue;
                }
                _ => continue,
            };
            let now = Instant::now();
            // Already stopped: what was left stays what was left, and the
            // new wait's ceiling runs.
            let left = self.paused.map_or_else(
                || deadline.deadline().saturating_duration_since(now),
                |(left, _)| left,
            );
            self.paused = Some((left, wait));
            deadline.as_mut().reset(now + ceiling);
        }
    }

    /// The reader answered a card: a stopped QUESTION goes on.
    pub fn on_answer(&mut self, deadline: Pin<&mut Sleep>) {
        if let Some((left, Wait::Ask)) = self.paused {
            self.paused = None;
            deadline.reset(Instant::now() + left);
        }
    }

    /// The clock is stopped.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use norte_proto::TaskId;
    use norte_proto::methods::AiRunAsk;

    const ASK_MAX: Duration = Duration::from_secs(30);

    fn started() -> AiRunEvent {
        AiRunEvent::CommandStarted {
            step: 1,
            task: TaskId::new(7),
            line: "sleep 900".into(),
            sandboxed: true,
        }
    }

    fn done() -> AiRunEvent {
        AiRunEvent::CommandDone {
            step: 1,
            exit: Some(0),
            killed: None,
        }
    }

    fn ask() -> AiRunEvent {
        AiRunEvent::Ask {
            id: 1,
            ask: AiRunAsk::Unknown,
        }
    }

    fn left(deadline: &Pin<&mut Sleep>) -> Duration {
        deadline
            .deadline()
            .saturating_duration_since(Instant::now())
    }

    /// The daemon's answer and the command's start race: when the start is
    /// seen first, the answer must not put the command on the run's clock.
    #[tokio::test]
    async fn an_answer_seen_after_the_command_started_does_not_resume_the_clock() {
        let deadline = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(deadline);
        let mut clock = RunClock::default();
        clock.on_events(&[ask()], ASK_MAX, deadline.as_mut());
        clock.on_events(&[started()], ASK_MAX, deadline.as_mut());
        clock.on_answer(deadline.as_mut());
        assert!(clock.is_paused());
        assert!(
            left(&deadline) > Duration::from_mins(10),
            "{:?}",
            left(&deadline)
        );
        clock.on_events(&[done()], ASK_MAX, deadline.as_mut());
        assert!(!clock.is_paused());
        assert!(left(&deadline) <= Duration::from_secs(10));
    }

    #[tokio::test]
    async fn an_answer_resumes_a_question() {
        let deadline = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(deadline);
        let mut clock = RunClock::default();
        clock.on_events(&[ask()], ASK_MAX, deadline.as_mut());
        assert!(left(&deadline) > Duration::from_secs(20));
        clock.on_answer(deadline.as_mut());
        assert!(!clock.is_paused());
        assert!(left(&deadline) <= Duration::from_secs(10));
    }

    /// One batch can end a command and start the next: both count.
    #[tokio::test]
    async fn every_event_of_a_batch_counts() {
        let deadline = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(deadline);
        let mut clock = RunClock::default();
        clock.on_events(&[started(), done(), started()], ASK_MAX, deadline.as_mut());
        assert!(clock.is_paused());
        assert!(left(&deadline) > Duration::from_mins(10));
    }
}
