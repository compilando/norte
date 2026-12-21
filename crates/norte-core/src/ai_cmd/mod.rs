//! The assistant runs shell commands, with the reader's permission
//! (ADR 0201): split and judge the line, ask, run it as a task.
#![cfg_attr(
    not(test),
    expect(dead_code, reason = "wired into the run loop by Engine::ai_command")
)]
#![cfg_attr(
    test,
    allow(dead_code, reason = "wired into the run loop by Engine::ai_command")
)]

pub(crate) mod classify;
pub(crate) mod exec;
pub(crate) mod lex;
pub(crate) mod lists;
