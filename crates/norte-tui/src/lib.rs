//! norte's TUI frontend (phase 3 M1): an orthodox dual-pane over the embedded
//! core. NO business logic (rule 7): list/copy/move live in `norte-core`;
//! here there is only UI state and rendering.
#![forbid(unsafe_code)]

pub mod ai_screen;
pub mod alt_menu;
pub mod app;
pub mod assistant;
pub mod command_bar;
pub mod config;
pub mod config_reload;
pub mod console;
pub mod context_menu;
pub mod diskmap;
pub mod dispatch;
pub mod event_loop;
pub mod fill;
pub mod gestures;
pub mod goto;
pub mod handoff;
pub mod help;
pub mod help_context;
pub mod help_render;
pub mod hints;
pub mod jobs;
pub mod keymap;
pub mod keys;
pub mod kitty_graphics;
pub mod listing;
pub mod logview;
pub mod lua;
pub mod metadata;
pub mod mouse;
pub mod mutations;
pub mod nav;
pub mod navigate;
pub mod orders;
pub mod overlays;
pub mod palette;
pub mod panel;
pub mod panelplugin;
pub mod paste;
pub mod path_edit;
pub mod preview;
pub mod probes;
pub mod processes;
pub mod rail_icons;
pub mod refresh;
pub mod screens;
pub mod searchpanel;
pub mod session_push;
pub mod settings;
pub mod shortcuts_editor;
pub mod sixel;
pub mod splash;
/// The persistent subshell (#142, ADR 0084): a pty on unix, ConPTY with
/// PowerShell on Windows (ADR 0161).
pub mod subshell;
pub mod suspend;
pub mod tasks;
pub mod termpanel;
pub mod theme;
pub mod timeline;
pub mod tour;
pub mod trail;
pub mod wizard;
/// The tree pane lives in `norte-frontend` since the window also renders it:
/// it is presentation state, and two copies of the same model drift apart
/// (ADR 0066 D14). Re-exported so `crate::tree::` need not be rewritten in
/// twenty places.
pub use norte_frontend::tree;
pub mod tty;
pub mod turn;
pub mod ui;
/// User commands (ADR 0177): a key or the box runs one, in the background or
/// in the terminal panel.
pub mod user_cmd;
pub mod viewer;
pub mod viewer_open;
