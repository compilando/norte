//! The first-run welcome in the TUI (spec 2027-01-01, ADR 0209): when it
//! opens, what each key and click does, and how the choices get written.
//!
//! The model is the shared one (`norte_frontend::wizard`); what is here is
//! what only the terminal knows: the live theme, and that writing a setting
//! is a `persist_set` on a blocking thread, the same as the settings screen.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use norte_frontend::wizard::{Choices, Outcome, Wizard, WizardInit};
use norte_i18n::t;

use crate::ai_screen::{AiOps, AiOutcome};
use crate::app::App;
use crate::config;
use crate::jobs::InFlight;

/// Should the welcome open? Yes with `--setup`, or when there is no user
/// `norte.toml` and nobody has turned it off (`NORTE_NO_WIZARD`, which is
/// what the harnesses and the tests that start a real `ntc` set). Never in
/// `--pick` mode: there, the output is for another program.
pub async fn should_open(setup: bool, pick: bool) -> bool {
    if pick {
        return false;
    }
    if setup {
        return true;
    }
    if std::env::var_os("NORTE_NO_WIZARD").is_some() {
        return false;
    }
    let Some(dir) = config::user_config_dir() else {
        return false;
    };
    !tokio::fs::try_exists(dir.join("norte.toml"))
        .await
        .unwrap_or(true)
}

/// What the welcome opens with: what exists, starting on what is in use.
#[must_use]
pub fn init(app: &App, cfg: &config::LoadedConfig) -> WizardInit {
    // No language step when `--lang`/`NORTE_LANG` fixed it: the answer could
    // not apply until the next start.
    let languages = if norte_i18n::pinned_lang().is_some() {
        Vec::new()
    } else {
        norte_i18n::Lang::all()
    };
    WizardInit {
        presets: norte_frontend::keymap::presets::NAMES
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        themes: norte_frontend::theme::theme_names(&app.user_themes),
        languages,
        current_lang: Some(norte_i18n::active()),
        current_preset: cfg.common.preset.clone(),
        current_theme: cfg
            .common
            .ui_theme
            .clone()
            .unwrap_or_else(|| "default".to_owned()),
        current_layout: cfg.common.ui_layout.clone(),
        layout_customised: layout_customised(app, cfg.common.ui_layout.as_deref()),
        icons: true,
    }
}

/// Is the live tree something other than the named layout's factory tree
/// (split, a panel added, a session restored over it)? Then Panels offers
/// to keep it. Compared with the FACTORY tree, not a user file of that name:
/// a mismatch only costs the reader an extra "keep" row, the safe side.
fn layout_customised(app: &App, named: Option<&str>) -> bool {
    norte_frontend::layout::presets::tree(named.unwrap_or("orthodox"))
        .map_or(true, |factory| factory != app.layout)
}

/// Opens the welcome.
pub fn open(app: &mut App, cfg: &config::LoadedConfig) {
    app.wizard = Some(Wizard::new(init(app, cfg)));
}

/// `app.setup-reset`, approved: starts `dir/norte.toml` over keeping the
/// favorites (a backup first), then the welcome on what is EFFECTIVE now —
/// the layers reread, so a system-wide theme is what Esc keeps, not a
/// `default` written over it. The watcher's reload brings the rest of the
/// screen in line.
pub async fn reset_and_open(app: &mut App, dir: std::path::PathBuf, stamp: String) {
    let layers = config::standard_layers_with_profile(app.active_profile.as_deref());
    let done = tokio::task::spawn_blocking(move || {
        let backup = norte_config::reset_keeping_favorites(&dir, &stamp)?;
        // A file that no longer loads is reported by the reload; the welcome
        // then opens on the built-in defaults.
        Ok::<_, std::io::Error>((backup, config::load(&layers).ok()))
    })
    .await;
    let cfg = match done {
        Ok(Ok((backup, cfg))) => {
            app.message = Some(match backup {
                // Lossy for display only (rule 1), masked like any path.
                Some(backup) => norte_i18n::ta(
                    "setup-reset-done",
                    &[(
                        "backup",
                        &norte_encoding::mask_terminal_hazards(&backup.to_string_lossy()),
                    )],
                ),
                None => t("setup-reset-none"),
            });
            cfg
        }
        Ok(Err(e)) => {
            app.message = Some(norte_i18n::ta(
                "setup-reset-failed",
                &[("error", &crate::app::io_error_category(&e))],
            ));
            return;
        }
        // It did not finish: nothing says the file was reset, so no welcome
        // claims it was.
        Err(e) => {
            tracing::error!(error = %e, "the reset did not finish");
            app.message = Some(t("msg-settings-save-crashed"));
            return;
        }
    };
    app.reload_soon = true;
    let init = match &cfg {
        Some(cfg) => init(app, cfg),
        None => WizardInit {
            presets: norte_frontend::keymap::presets::NAMES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            themes: norte_frontend::theme::theme_names(&app.user_themes),
            languages: if norte_i18n::pinned_lang().is_some() {
                Vec::new()
            } else {
                norte_i18n::Lang::all()
            },
            current_lang: Some(norte_i18n::active()),
            current_preset: config::DEFAULT_PRESET.to_owned(),
            current_theme: "default".to_owned(),
            current_layout: None,
            layout_customised: layout_customised(app, None),
            icons: true,
        },
    };
    app.wizard = Some(Wizard::new(init));
}

/// A key with the welcome open. Returns what the run loop must DO (write,
/// test, close); `None` = it only moved. The theme preview applies to the
/// `App` at once: what you see while moving is what you are choosing.
pub fn apply_key(app: &mut App, key: KeyEvent) -> Option<Outcome> {
    let plain = key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT;
    if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
        app.quit = true;
        return None;
    }
    let w = app.wizard.as_mut()?;
    let outcome = match key.code {
        KeyCode::Up if plain => {
            w.up();
            None
        }
        KeyCode::Down if plain => {
            w.down();
            None
        }
        KeyCode::Left if plain => {
            w.left();
            None
        }
        KeyCode::Right if plain => {
            w.right();
            None
        }
        KeyCode::Tab if plain => {
            w.tab();
            None
        }
        KeyCode::Backspace if plain => {
            w.back();
            None
        }
        KeyCode::Enter if plain => Some(w.confirm()),
        KeyCode::Esc if plain => Some(w.dismiss()),
        KeyCode::Char(c) if plain => {
            w.type_char(c);
            None
        }
        _ => None,
    };
    settle(app, outcome)
}

/// A pasted text: into the key field, if it has the keys.
pub fn paste(app: &mut App, text: &str) {
    if let Some(w) = app.wizard.as_mut() {
        w.paste(text);
    }
}

/// A mouse event over the welcome: steps, rows, toggle and buttons, through
/// the same model calls as the keys.
pub fn on_mouse(app: &mut App, ev: MouseEvent) -> Option<Outcome> {
    if !matches!(ev.kind, MouseEventKind::Down(MouseButton::Left)) {
        return None;
    }
    let area = app.last_frame?;
    let zones = crate::ui::welcome_zones(app, area);
    let hit =
        |r: &ratatui::layout::Rect| ev.row == r.y && ev.column >= r.x && ev.column < r.x + r.width;
    let w = app.wizard.as_mut()?;
    let outcome = if let Some((_, step)) = zones.steps.iter().find(|(r, _)| hit(r)) {
        w.jump(*step);
        None
    } else if let Some((_, b)) = zones.buttons.iter().find(|(r, _)| hit(r)) {
        Some(w.press(*b))
    } else if let Some((_, i)) = zones.toggle.iter().find(|(r, _)| hit(r)) {
        w.set_toggle(*i);
        None
    } else if let Some((_, i)) = zones.rows.iter().find(|(r, _)| hit(r)) {
        w.select_row(*i);
        None
    } else {
        None
    };
    settle(app, outcome)
}

/// After a key or a click: drop `Continue`, close on finishing, and keep
/// the theme in step with the cursor.
fn settle(app: &mut App, outcome: Option<Outcome>) -> Option<Outcome> {
    app.needs_frame = true;
    let outcome = outcome.filter(|o| *o != Outcome::Continue);
    match outcome {
        Some(Outcome::Done(_) | Outcome::Dismissed { .. }) => app.wizard = None,
        _ => preview(app),
    }
    outcome
}

/// The live preview of the theme under the cursor (Look step).
fn preview(app: &mut App) {
    let Some(name) = app.wizard.as_ref().and_then(Wizard::preview_theme) else {
        return;
    };
    // A preset or an already-loaded user theme: no disk access on a keypress.
    if let Some(theme) = norte_frontend::theme::theme_by_name(&name, &app.user_themes) {
        app.theme = crate::theme::TuiTheme::new(theme, app.theme.depth());
    }
}

/// Runs what the welcome asked for: a provider test off the loop, or the
/// writes.
pub async fn act(
    app: &mut App,
    backend: &norte_core::backend::Backend,
    ops: &Arc<dyn AiOps>,
    work: &mut InFlight,
    outcome: Outcome,
) {
    match outcome {
        Outcome::Test(spec, key) => {
            if let Some(h) = work.ai_test.take() {
                h.abort();
            }
            let ops = Arc::clone(ops);
            work.ai_test = Some(
                work.ai_settings
                    .spawn(async move { AiOutcome::Tested(ops.test(spec, key).await) }),
            );
        }
        other => finish(app, backend, ops, work, other).await,
    }
}

/// The settings a finished welcome writes, as `(table, key, value)`.
fn writes(outcome: &Outcome) -> Vec<(&'static str, &'static str, toml_edit::Value)> {
    let mut out = Vec::new();
    match outcome {
        Outcome::Language(tag) => out.push(("ui", "lang", tag.as_str().into())),
        Outcome::Done(c) => {
            let Choices {
                preset,
                theme,
                layout,
                updates,
                ..
            } = c;
            if let Some(p) = preset {
                out.push(("keymap", "preset", p.as_str().into()));
            }
            out.push(("ui", "theme", theme.as_deref().unwrap_or("default").into()));
            if let Some(l) = layout {
                out.push(("ui", "layout", l.as_str().into()));
            }
            if let Some(u) = updates {
                out.push(("updates", "check", (*u).into()));
            }
        }
        // The theme it was OPENED with, not `default`: `ntc --setup` + Esc
        // over a `theme = "nord"` used to bury it (review B1). The file
        // existing is the "already answered" mark.
        Outcome::Dismissed { keep_theme } => {
            out.push(("ui", "theme", keep_theme.as_str().into()));
        }
        Outcome::Continue | Outcome::Test(..) => {}
    }
    out
}

/// Writes what was chosen. The language alone and at once (ADR 0188): the
/// watcher's reload switches the screen to it while the welcome goes on.
/// Icons go to the `file-icons` plugin; a provider through the same job as
/// Settings → AI.
pub async fn finish(
    app: &mut App,
    backend: &norte_core::backend::Backend,
    ops: &Arc<dyn AiOps>,
    work: &mut InFlight,
    outcome: Outcome,
) {
    let Some(dir) = app.config_write_dir() else {
        app.message = Some(t("msg-settings-no-config-dir"));
        return;
    };
    let mid_way = matches!(outcome, Outcome::Language(_));
    let list = writes(&outcome);
    let write_dir = dir.clone();
    let write = tokio::task::spawn_blocking(move || {
        list.into_iter().try_for_each(|(table, key, value)| {
            config::persist_set(&write_dir, table, key, value).map(|_| ())
        })
    })
    .await;
    match write {
        Ok(Ok(())) if mid_way => app.reload_soon = true,
        Ok(Ok(())) => app.message = Some(t("wizard-done")),
        Ok(Err(e)) => {
            app.message = Some(norte_i18n::ta(
                "msg-settings-save-failed",
                &[("error", &crate::app::io_error_category(&e))],
            ));
        }
        Err(e) => {
            tracing::error!(error = %e, "the welcome's write did not finish");
            app.message = Some(t("msg-settings-save-crashed"));
        }
    }
    let Outcome::Done(c) = outcome else {
        return;
    };
    // The layout now, not at the next start: the reader just watched it in
    // the preview. Through the SAME loader startup uses, so a user
    // `layouts/<name>.toml` wins here as it will at the next start.
    if let (Some(name), Some(layouts_dir)) = (c.layout.clone(), config::user_config_dir()) {
        let name = std::ffi::OsString::from(name);
        let n = name.clone();
        let loaded = tokio::task::spawn_blocking(move || {
            norte_frontend::layout::config::load(&layouts_dir, &n)
        })
        .await
        .unwrap_or_else(|_| Err(norte_frontend::layout::LayoutError::NotFound(String::new())));
        app.apply_loaded_layout(&name, loaded);
    }
    // "Show me around": over the screen the reader just chose.
    if c.tour {
        crate::tour::open(app);
    }
    if let Some(icons) = c.icons {
        let style = if icons { "emoji" } else { "ascii" };
        if let Err(e) = backend
            .plugin_set_config("file-icons", "style", style)
            .await
        {
            tracing::info!(error = %e, "no file-icons plugin: the welcome's icon choice does not apply");
        }
    }
    // The AI table lives in the USER layer, never a profile (ADR 0194).
    if let (Some(dialog), Some(ai_dir)) = (c.ai, norte_config::user_config_dir()) {
        let ops = Arc::clone(ops);
        work.ai_settings.spawn(async move {
            AiOutcome::Applied(Box::new(
                crate::ai_screen::save_dialog(ops, dialog, ai_dir).await,
            ))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testutil::app_two_panes;
    use norte_frontend::wizard::Step;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn init() -> WizardInit {
        WizardInit {
            presets: vec!["orthodox".into(), "vim".into()],
            themes: vec!["default".into(), "nord".into()],
            current_preset: "orthodox".into(),
            current_theme: "default".into(),
            icons: true,
            ..WizardInit::default()
        }
    }

    /// The theme is previewed live on Look, and Esc on the first step
    /// closes with `Dismissed`.
    #[test]
    fn the_theme_is_seen_live_and_esc_dismisses() {
        let mut app = app_two_panes();
        // Truecolor, not the process's `COLORTERM`/`TERM`: at 16 colours
        // default and nord paint the selection alike and this proves nothing.
        app.theme = crate::theme::TuiTheme::new(
            norte_theme::Theme::preset_default(),
            norte_theme::ColorDepth::Truecolor,
        );
        app.wizard = Some(Wizard::new(init()));
        assert_eq!(apply_key(&mut app, key(KeyCode::Enter)), None);
        assert_eq!(app.wizard.as_ref().map(Wizard::step), Some(Step::Look));
        let before = app.theme.role(norte_theme::Role::Selection);
        assert_eq!(apply_key(&mut app, key(KeyCode::Down)), None);
        assert_ne!(
            app.theme.role(norte_theme::Role::Selection),
            before,
            "nord is visible while it is being chosen"
        );

        app.wizard = Some(Wizard::new(init()));
        assert_eq!(
            apply_key(&mut app, key(KeyCode::Esc)),
            Some(Outcome::Dismissed {
                keep_theme: "default".into()
            })
        );
        assert!(app.wizard.is_none());
    }

    #[test]
    fn a_finished_welcome_writes_the_layout() {
        let c = Choices {
            layout: Some("krusader".into()),
            theme: Some("nord".into()),
            ..Choices::default()
        };
        let w = writes(&Outcome::Done(c));
        assert!(
            w.iter()
                .any(|(t, k, v)| *t == "ui" && *k == "layout" && v.as_str() == Some("krusader")),
            "{w:?}"
        );
        assert!(
            w.iter()
                .any(|(t, k, v)| *t == "ui" && *k == "theme" && v.as_str() == Some("nord"))
        );
    }
}
