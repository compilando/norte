//! The clock of an assistant run (`ai.run`, ADR 0199–0201), for whoever
//! enforces its deadline: the daemon, or a panel driving the run.

use std::time::Duration;

use norte_proto::methods::AiRunEvent;

/// The longest one command of a run keeps it waiting (ADR 0201): the run
/// tool's ten-minute timeout, the grace to kill its group twice, and a
/// margin. A run's clock stops under it while the command runs.
pub const AI_COMMAND_CEILING: Duration = Duration::from_secs(600 + 2 * 2 + 5);

/// What a batch of a run's events does to its clock. A question stops it
/// under `ask_max`; a command running is not the provider stalling either,
/// and stops it under [`AI_COMMAND_CEILING`]; the command over restarts it
/// with what was `paused`. The answer to a question restarts it where the
/// answer is sent.
///
/// ```
/// use std::time::Duration;
/// use norte_client::ai_clock::{AI_COMMAND_CEILING, run_clock};
/// use norte_proto::TaskId;
/// use norte_proto::methods::AiRunEvent;
///
/// let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
/// rt.block_on(async {
///     let deadline = tokio::time::sleep(Duration::from_secs(10));
///     tokio::pin!(deadline);
///     let mut paused = None;
///     let started = AiRunEvent::CommandStarted {
///         step: 1, task: TaskId::new(7), line: "sleep 60".into(), sandboxed: true,
///     };
///     run_clock(&[started], Duration::from_secs(30), &mut paused, deadline.as_mut());
///     assert!(paused.is_some(), "stopped while it runs");
///     let left = deadline.deadline() - tokio::time::Instant::now();
///     assert!(left > Duration::from_secs(600) && left <= AI_COMMAND_CEILING);
///     let done = AiRunEvent::CommandDone { step: 1, exit: Some(0), killed: None };
///     run_clock(&[done], Duration::from_secs(30), &mut paused, deadline.as_mut());
///     assert!(paused.is_none(), "running again");
/// });
/// ```
pub fn run_clock(
    events: &[AiRunEvent],
    ask_max: Duration,
    paused: &mut Option<Duration>,
    deadline: std::pin::Pin<&mut tokio::time::Sleep>,
) {
    let now = tokio::time::Instant::now();
    for e in events {
        match (e, *paused) {
            (AiRunEvent::Ask { .. } | AiRunEvent::CommandStarted { .. }, None) => {
                let ceiling = if matches!(e, AiRunEvent::Ask { .. }) {
                    ask_max
                } else {
                    AI_COMMAND_CEILING
                };
                *paused = Some(deadline.deadline().saturating_duration_since(now));
                deadline.reset(now + ceiling);
                return;
            }
            (AiRunEvent::CommandDone { .. }, Some(left)) => {
                *paused = None;
                deadline.reset(now + left);
                return;
            }
            _ => {}
        }
    }
}
