//! The assistant runs shell commands, with the reader's permission
//! (ADR 0201): split and judge the line, ask, run it as a task.

pub(crate) mod classify;
pub(crate) mod engine;
pub(crate) mod env;
pub(crate) mod exec;
pub(crate) mod import;
pub(crate) mod lex;
pub(crate) mod lists;
