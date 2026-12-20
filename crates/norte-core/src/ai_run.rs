//! The assistant as a TASK (`ai.run`, ADR 0199): `ai.chat`'s loop, with
//! `find`, skills and a step event per tool call. Read-only in this
//! version; the reply contract and the vetting are `ai_chat`'s.
//!
//! The task is submitted by [`crate::Engine::ai_run_as`]; this module holds
//! its body.

use std::fmt::Write as _;
use std::time::Instant;

use norte_ai::JsonContract;
use norte_proto::methods::{
    AiChatTurn, AiFindKind, AiFindQuery, AiRunEvent, AiRunEvents, AiRunParams, AiSkillContent,
    FsSearchParams,
};
use norte_proto::{EntryKind, Error, VPath};
use tokio::sync::mpsc;

use crate::ai_chat::{
    CancelOnDrop, FindArgs, LINK_REFUSAL, MAX_LIST, Reply, Settled, ToolCall, build_request, drain,
    parse_reply, settle, system_prompt, tool_error,
};
use crate::ai_skills::{Catalogue, Skill, TOOLS_KNOWN};
use crate::scheduler::TaskCtx;

/// Tool rounds per run (`ai.chat` keeps its 6).
pub const AI_RUN_MAX_ROUNDS: usize = 12;

/// Hits a `find` walks before it stops and says "at least".
pub const AI_FIND_MAX_HITS: u32 = 5_000;

/// How long one `find` walks before it stops and says "at least". Well
/// under the five minutes a whole run gets: a rare name over `~` with its
/// `node_modules` would otherwise spend them all and end the run unanswered.
pub const AI_FIND_MAX_TIME: std::time::Duration = std::time::Duration::from_mins(1);

/// The caps of one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiRunLimits {
    /// Tool rounds before the run ends with an answer saying so.
    pub max_rounds: usize,
    /// Hits one `find` walks.
    pub find_max_hits: u32,
    /// Time one `find` walks.
    pub find_max_time: std::time::Duration,
}

impl Default for AiRunLimits {
    fn default() -> Self {
        Self {
            max_rounds: AI_RUN_MAX_ROUNDS,
            find_max_hits: AI_FIND_MAX_HITS,
            find_max_time: AI_FIND_MAX_TIME,
        }
    }
}

/// What one tool call left: the text the model reads, and the step's facts.
struct Outcome {
    text: String,
    count: Option<u64>,
    at_least: bool,
    unreadable: Option<u64>,
    refused: bool,
    find: Option<AiFindQuery>,
}

impl Outcome {
    fn text(text: String) -> Self {
        let refused = text.starts_with("refused");
        Self {
            text,
            count: None,
            at_least: false,
            unreadable: None,
            refused,
            find: None,
        }
    }

    fn refused(why: &str) -> Self {
        Self::text(format!("refused: {why}"))
    }
}

/// The tools the model may call now: the active skill's, or all of them
/// plus `skill` when the catalogue offers one it may choose.
fn allowed_tools(active: Option<&Skill>, skills: &Catalogue) -> Vec<String> {
    if let Some(s) = active {
        return s.tools.clone();
    }
    let mut tools: Vec<String> = TOOLS_KNOWN.iter().map(|t| (*t).to_owned()).collect();
    if choosable(skills).next().is_some() {
        tools.push("skill".to_owned());
    }
    tools
}

/// The skills the model may pick by itself: those that send no content.
fn choosable(skills: &Catalogue) -> impl Iterator<Item = &Skill> {
    skills
        .skills
        .iter()
        .filter(|s| s.content == AiSkillContent::None)
}

fn contract(tools: &[String]) -> JsonContract {
    let mut names = vec![String::new()];
    names.extend(tools.iter().cloned());
    JsonContract::new(
        "norte_run_turn",
        serde_json::json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["kind", "text", "note", "tool", "path", "n", "name",
                         "min_bytes", "max_bytes", "days", "recursive", "type"],
            "properties": {
                "kind": {"type": "string", "enum": ["order", "answer", "command", "tool"]},
                "text": {"type": "string"},
                "note": {"type": "string"},
                "tool": {"type": "string", "enum": names},
                "path": {"type": "string"},
                "n": {"type": "integer"},
                "name": {"type": "string"},
                "min_bytes": {"type": "integer"},
                "max_bytes": {"type": "integer"},
                "days": {"type": "integer"},
                "recursive": {"type": "boolean"},
                "type": {"type": "string", "enum": ["", "file", "dir"]}
            }
        }),
    )
}

fn prompt(p: &AiRunParams, tools: &[String], active: Option<&Skill>, skills: &Catalogue) -> String {
    let mut s = system_prompt(&p.here, p.other.as_ref());
    let _ = write!(
        s,
        "\n\nThis is a RUN: you may call tools several times before you reply. \
         The tools you may call now: {}. \
         Your JSON object also carries `name`, `min_bytes`, `max_bytes`, `days`, \
         `recursive` and `type`; use \"\", 0 or false when they do not apply.\n\
         `find` searches under `path` by a name glob (`name`, e.g. `*.pdf`; a \
         name without wildcards matches anywhere in the name), \
         size in bytes (`min_bytes`, `max_bytes`), `days` (modified in the last N \
         days), `recursive` (into subfolders) and `type` (`file`, `dir`, or \"\" \
         for both). It answers `count`, `at_least` (true when it stopped at its \
         cap: then say \"at least\"), `unreadable` (folders it could not read) \
         and the first names. Report counts exactly as the tool gives them.",
        tools.join(", ")
    );
    if let Some(skill) = active {
        let _ = write!(s, "\n\nSkill: {}\n{}", skill.title, skill.body);
    } else if tools.iter().any(|t| t == "skill") {
        s.push_str(
            "\n\nSkills you may follow: call the tool `skill` with `path` set to \
             its name, then follow its instructions.",
        );
        for skill in choosable(skills) {
            // Capped: every description rides in every request's prompt.
            let description: String = skill.description.chars().take(200).collect();
            let _ = write!(s, "\n- {}: {description}", skill.name);
        }
    }
    s
}

/// The tool's name and what it looks at, for the step event.
fn describe(call: &ToolCall) -> (&'static str, Option<VPath>) {
    match call {
        ToolCall::List(p) => ("list", Some(p.clone())),
        ToolCall::Stat(p) => ("stat", Some(p.clone())),
        ToolCall::Sizes(p) => ("sizes", Some(p.clone())),
        ToolCall::Log(_) => ("log", None),
        ToolCall::Find(a) => ("find", Some(a.root.clone())),
        ToolCall::Skill(_) => ("skill", None),
    }
}

/// Under one of the panes and under no denied prefix.
fn within(roots: &[&VPath], denied: &[VPath], path: &VPath) -> bool {
    roots.iter().any(|r| crate::policy::is_under(r, path))
        && !denied.iter().any(|d| crate::policy::is_under(d, path))
}

/// `path` below `root`, each segment escaped as the grammar writes it.
fn relative(root: &VPath, path: &VPath) -> String {
    path.segments()
        .skip(root.segments().count())
        .map(norte_orders::escape_name)
        .collect::<Vec<_>>()
        .join("/")
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The body of an `ai.run` task.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn run(
    engine: &crate::Engine,
    p: AiRunParams,
    skills: Catalogue,
    limits: AiRunLimits,
    provider: norte_ai::SharedAiProvider,
    config: crate::ai::AiConfig,
    tx: mpsc::Sender<AiRunEvents>,
    ctx: &TaskCtx,
) -> Result<(), Error> {
    let task_id = ctx.progress.snapshot().task_id;
    // The owner stopped reading: nobody would see the rest.
    let send = |events: Vec<AiRunEvent>| {
        let tx = tx.clone();
        async move {
            tx.send(AiRunEvents { task_id, events })
                .await
                .map_err(|_| Error::Cancelled)
        }
    };
    let roots: Vec<&VPath> = std::iter::once(&p.here).chain(p.other.as_ref()).collect();
    let mut active: Option<Skill> = p.skill.as_ref().and_then(|n| skills.get(n).cloned());
    let mut rounds: Vec<(String, String)> = Vec::new();
    let mut bad_replies = 0;
    let mut vetted_out = false;
    let mut step: u32 = 0;
    loop {
        ctx.checkpoint().await?;
        let tools = allowed_tools(active.as_ref(), &skills);
        let mut req = build_request(&p.messages, &p.here, p.other.as_ref(), &rounds);
        req.system = Some(prompt(&p, &tools, active.as_ref(), &skills));
        req.json_schema = Some(contract(&tools));
        config.cap_output(&mut req);
        let raw = tokio::select! {
            () = ctx.cancel.cancelled() => return Err(Error::Cancelled),
            r = drain(&*provider, req) => r?,
        };
        let reply = match parse_reply(&raw, &p.here) {
            Ok(r) => r,
            Err(e) => {
                bad_replies += 1;
                if bad_replies >= 2 {
                    let text = format!("(the assistant did not answer in the expected form: {e})");
                    send(vec![AiRunEvent::Turn {
                        turn: AiChatTurn::Answer { text },
                    }])
                    .await?;
                    return Ok(());
                }
                rounds.push((raw, format!("refused: {e}; reply with one JSON object")));
                continue;
            }
        };
        let call = match reply {
            Reply::Tool(call) => call,
            last => match settle(last, &p.here, &roots, &mut vetted_out) {
                Settled::Turn(turn) => {
                    send(vec![AiRunEvent::Turn { turn }]).await?;
                    return Ok(());
                }
                Settled::Retry(why) => {
                    rounds.push((raw, why));
                    continue;
                }
            },
        };
        if usize::try_from(step).unwrap_or(usize::MAX) >= limits.max_rounds {
            let text = "(the assistant kept looking and did not finish)".to_owned();
            send(vec![AiRunEvent::Turn {
                turn: AiChatTurn::Answer { text },
            }])
            .await?;
            return Ok(());
        }
        step += 1;
        let (tool, path) = describe(&call);
        send(vec![AiRunEvent::Step {
            step,
            tool: tool.to_owned(),
            path,
        }])
        .await?;
        let started = Instant::now();
        let mut chosen = None;
        let out = if tools.iter().any(|t| t == tool) {
            match &call {
                ToolCall::Skill(name) => match skills.get(name) {
                    None => Outcome::refused(&format!("there is no skill called {name}")),
                    Some(s) if s.content != AiSkillContent::None => {
                        Outcome::refused("the reader must choose that skill")
                    }
                    Some(s) => {
                        chosen = Some(s.clone());
                        Outcome::text(format!("following the skill {name}"))
                    }
                },
                ToolCall::Find(args) => {
                    if !within(&roots, &config.denied_prefixes, &args.root) {
                        Outcome::refused("outside the reader's panes")
                    } else if engine.through_a_link(&roots, &args.root, true).await {
                        Outcome::text(LINK_REFUSAL.to_owned())
                    } else {
                        engine.ai_find(args, &config, limits, ctx).await?
                    }
                }
                other => Outcome::text(engine.run_tool(other, &roots, &config, &ctx.cancel).await),
            }
        } else {
            Outcome::refused(&format!("the tool `{tool}` is not allowed now"))
        };
        if let Some(s) = chosen {
            send(vec![AiRunEvent::Skill {
                name: s.name.clone(),
            }])
            .await?;
            active = Some(s);
        }
        send(vec![AiRunEvent::StepDone {
            step,
            count: out.count,
            at_least: out.at_least,
            unreadable: out.unreadable,
            refused: out.refused,
            ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            find: out.find,
        }])
        .await?;
        ctx.progress.update(|pr| pr.entries_done = u64::from(step));
        rounds.push((raw, out.text));
    }
}

impl crate::Engine {
    /// One `find`: an `fs.search` under the panes, capped, its hits under a
    /// denied prefix cut. Cancelling the run cancels the walk.
    async fn ai_find(
        &self,
        args: &FindArgs,
        config: &crate::ai::AiConfig,
        limits: AiRunLimits,
        ctx: &TaskCtx,
    ) -> Result<Outcome, Error> {
        let mut params = FsSearchParams::new(args.root.clone());
        // The search form's rule (`norte_frontend::search::name_glob_of`): a
        // bare name matches anywhere, so the results tab finds the same set.
        params.name_glob = (!args.name.is_empty()).then(|| {
            if args.name.contains(['*', '?', '[', '{']) {
                args.name.clone()
            } else {
                format!("*{}*", args.name)
            }
        });
        params.max_hits = Some(limits.find_max_hits);
        params.recursive = args.recursive;
        params.kinds = match args.kind {
            AiFindKind::File => vec![EntryKind::File],
            AiFindKind::Dir => vec![EntryKind::Dir],
            _ => Vec::new(),
        };
        params.min_size = args.min_bytes;
        params.max_size = args.max_bytes;
        params.mtime_after = args
            .days
            .map(|d| now_ms().saturating_sub(i64::from(d) * 86_400_000));
        // The daemon's own state (keys, journal, sessions) too: a run is a
        // User task, which `walk_exclusions` leaves unfenced, but the model
        // steering it can be steered by a file name.
        params.exclude_roots = config
            .denied_prefixes
            .iter()
            .cloned()
            .chain(crate::policy::protected_roots())
            .filter(|d| crate::policy::is_under(&args.root, d))
            .collect();
        let (handle, mut rx) = match self.search_as(params, crate::journal::Actor::User).await {
            Ok(x) => x,
            Err(e) => return Ok(Outcome::text(tool_error(&e))),
        };
        let progress = handle.progress();
        // Every way out but the end of the walk cancels it.
        let _guard = CancelOnDrop(handle.cancel_token());
        let (mut seen, mut count) = (0u64, 0u64);
        let mut names = Vec::new();
        let out_of_time = tokio::time::sleep(limits.find_max_time);
        tokio::pin!(out_of_time);
        let mut stopped = false;
        loop {
            let batch = tokio::select! {
                biased;
                () = ctx.cancel.cancelled() => return Err(Error::Cancelled),
                () = &mut out_of_time => {
                    // `_guard` cancels the walk; what it found stands.
                    stopped = true;
                    None
                }
                b = rx.recv() => b,
            };
            let Some(batch) = batch else { break };
            for e in batch.entries {
                seen += 1;
                if config
                    .denied_prefixes
                    .iter()
                    .any(|d| crate::policy::is_under(d, &e.path))
                {
                    continue;
                }
                count += 1;
                if names.len() < MAX_LIST {
                    names.push(relative(&args.root, &e.path));
                }
            }
        }
        let unreadable = progress.borrow().unreadable;
        let at_least = stopped || seen >= u64::from(limits.find_max_hits);
        let more = count.saturating_sub(names.len() as u64);
        let text = serde_json::json!({
            "count": count,
            "at_least": at_least,
            "unreadable": unreadable,
            "paths": names,
            "more": more,
        })
        .to_string();
        Ok(Outcome {
            text,
            count: Some(count),
            at_least,
            unreadable,
            refused: false,
            find: Some(AiFindQuery {
                root: args.root.clone(),
                name: args.name.clone(),
                min_bytes: args.min_bytes,
                max_bytes: args.max_bytes,
                days: args.days,
                recursive: args.recursive,
                kind: args.kind,
            }),
        })
    }
}
