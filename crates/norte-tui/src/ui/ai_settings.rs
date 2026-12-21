//! Settings → AI painted (ADR 0194): the rows, and the provider dialog
//! over them. The key is never painted: only its dots.

use norte_frontend::ai_settings::{AiRow, TestState, provider_key_label, test_reason_key};
use norte_i18n::{t, ta};
use norte_theme::Role;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use super::{centered, clear_modal};
use crate::ai_screen::{AiDialogScreen, AiScreen, Field};
use crate::app::display_name;
use crate::theme::TuiTheme;

/// Shown text from free text the daemon or the reader supplied.
fn shown(s: &str) -> String {
    display_name(s.as_bytes()).0
}

fn tri(v: Option<bool>) -> String {
    t(match v {
        None => "ai-tri-auto",
        Some(true) => "ai-tri-yes",
        Some(false) => "ai-tri-no",
    })
}

/// `‹chosen›  other  other`.
fn choices<'a>(items: impl Iterator<Item = (String, bool)> + 'a) -> String {
    items
        .map(|(s, chosen)| if chosen { format!("‹{s}›") } else { s })
        .collect::<Vec<_>>()
        .join("  ")
}

fn row_line(row: &AiRow) -> Line<'static> {
    match row {
        AiRow::Toggle { which, on } => Line::raw(format!(
            " [{}] {}",
            if *on { "x" } else { " " },
            t(which.label_key())
        )),
        AiRow::Role { role, current } => Line::raw(format!(
            " {}: ‹ {} ›",
            t(role.label_key()),
            current.as_deref().map_or_else(|| t("ai-role-none"), shown)
        )),
        AiRow::OutputCap(cap) => Line::raw(format!(
            " {}: {}",
            t("ai-row-output-cap"),
            cap.map_or_else(|| t("ai-output-cap-none"), |n| n.to_string())
        )),
        AiRow::Provider(p) => {
            let mut badges = Vec::new();
            if p.reads_documents {
                badges.push(t("ai-badge-documents"));
            }
            if p.reads_images {
                badges.push(t("ai-badge-vision"));
            }
            let badges = if badges.is_empty() {
                String::new()
            } else {
                format!(" · {}", badges.join(", "))
            };
            Line::raw(format!(
                " {}  {} · {} · {}{badges}",
                shown(&p.name),
                shown(&p.kind),
                shown(&p.model),
                t(provider_key_label(p).0),
            ))
        }
        AiRow::AddProvider => Line::raw(format!(" + {}", t("ai-row-add-provider"))),
        AiRow::Consent(c) => {
            let (root, _) = norte_frontend::path_display(&c.root);
            Line::raw(format!(
                " ✓ {}  ({})",
                norte_i18n::ta(
                    "ai-row-consent",
                    &[
                        ("skill", &shown(&c.skill)),
                        ("provider", &shown(&c.provider)),
                        ("root", &norte_encoding::mask_terminal_hazards(&root)),
                    ]
                ),
                t("ai-consent-revoke-hint")
            ))
        }
    }
}

/// The screen, over settings.
pub(crate) fn draw_ai_screen(frame: &mut Frame<'_>, screen: &AiScreen, theme: &TuiTheme) {
    let width = frame
        .area()
        .width
        .saturating_sub(8)
        .clamp(30, 90)
        .min(frame.area().width);
    let height = frame.area().height.saturating_sub(6).max(8);
    let area = centered(frame.area(), width, height);
    clear_modal(frame, area, theme);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(
            " {} → {} ",
            t("settings-title"),
            t("settings-section-ai")
        ))
        .title_style(theme.role(Role::Title))
        .title_bottom(Line::raw(format!(" {} ", t("ai-screen-hint"))))
        .border_style(theme.role(Role::ModalBorder));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines: Vec<Line<'static>> = Vec::new();
    let said = |key: &str, role: Role| Line::styled(format!(" {}", t(key)), theme.role(role));
    if let Some(c) = screen
        .section
        .as_ref()
        .and_then(norte_frontend::ai_settings::AiSection::conflict)
    {
        lines.push(said(c, Role::Error));
    }
    if let Some(n) = screen.notice {
        lines.push(said(n, Role::Warning));
    }
    if screen.unavailable {
        lines.push(said("ai-unavailable", Role::Error));
    } else if screen.section.is_none() {
        lines.push(said("ai-loading", Role::Muted));
    }
    for (i, row) in screen.painted_rows().iter().enumerate() {
        let line = row_line(row);
        lines.push(if i == screen.cursor && screen.dialog.is_none() {
            line.style(theme.role(Role::Selection))
        } else {
            line
        });
    }
    frame.render_widget(Paragraph::new(lines), inner);

    if let Some(d) = &screen.dialog {
        draw_dialog(frame, d, area, theme);
    }
}

/// `› label: value`, highlighted when it has the keyboard.
fn field_line(
    d: &AiDialogScreen,
    field: Field,
    label_key: &str,
    value: String,
    theme: &TuiTheme,
) -> Line<'static> {
    let focused = d.field == field;
    let mark = if focused { "›" } else { " " };
    let line = Line::from(vec![
        Span::raw(format!(" {mark} {}: ", t(label_key))),
        Span::styled(value, theme.role(Role::InputBackground)),
    ]);
    if focused {
        line.style(theme.role(Role::Selection))
    } else {
        line
    }
}

/// The Test row, what it said, and the tested models to pick from.
fn test_lines(d: &AiDialogScreen, theme: &TuiTheme, lines: &mut Vec<Line<'static>>) {
    let dlg = &d.dialog;
    let (said, role) = match &dlg.test {
        TestState::Idle => (String::new(), Role::Muted),
        TestState::Running => (t("ai-dialog-testing"), Role::Muted),
        TestState::Passed { models, .. } => (
            ta("ai-dialog-test-ok", &[("count", &models.len().to_string())]),
            Role::Info,
        ),
        TestState::Failed(r) => (t(test_reason_key(*r)), Role::Error),
    };
    let mut line = field_line(d, Field::Test, "ai-dialog-test", String::new(), theme);
    line.spans.push(Span::styled(said, theme.role(role)));
    lines.push(line);
    if let TestState::Passed { models, .. } = &dlg.test
        && !models.is_empty()
    {
        let list = choices(models.iter().map(|m| (shown(m), *m == dlg.model)));
        lines.push(Line::styled(
            format!("     {list}"),
            theme.role(Role::Muted),
        ));
    }
}

fn dialog_lines(d: &AiDialogScreen, theme: &TuiTheme) -> Vec<Line<'static>> {
    let dlg = &d.dialog;
    let mut fields: Vec<(Field, &str, String)> = Vec::new();
    if dlg.editing.is_none() {
        // Only the chosen one, between the arrows that change it: twelve
        // presets do not fit on one line.
        let presets = format!("‹ {} ›", t(dlg.preset.label_key()));
        fields.push((Field::Preset, "ai-dialog-preset", presets));
        fields.push((Field::Name, "ai-dialog-name", shown(&dlg.name)));
    }
    let dots = dlg.key_display();
    let key = if dots.is_empty() && d.key_stored {
        t("ai-dialog-key-stored")
    } else {
        dots
    };
    fields.extend([
        (Field::BaseUrl, "ai-dialog-base-url", shown(&dlg.base_url)),
        (Field::Model, "ai-dialog-model", shown(&dlg.model)),
        (Field::Key, "ai-dialog-key", key),
        (Field::Documents, "ai-dialog-documents", tri(dlg.documents)),
        (Field::Vision, "ai-dialog-vision", tri(dlg.vision)),
    ]);
    let mut lines: Vec<Line<'static>> = fields
        .into_iter()
        .map(|(f, label, value)| field_line(d, f, label, value, theme))
        .collect();
    test_lines(d, theme, &mut lines);
    let save = if d.saving {
        t("ai-dialog-saving")
    } else {
        String::new()
    };
    lines.push(field_line(d, Field::Save, "ai-dialog-save", save, theme));
    if let Some(e) = d.error {
        lines.push(Line::styled(format!(" {}", t(e)), theme.role(Role::Error)));
    }
    if d.confirm_remove {
        lines.push(Line::styled(
            format!(" {}", t("ai-dialog-remove-confirm")),
            theme.role(Role::Warning),
        ));
    }
    lines
}

fn draw_dialog(frame: &mut Frame<'_>, d: &AiDialogScreen, over: Rect, theme: &TuiTheme) {
    let width = over.width.saturating_sub(6).clamp(30, 76).min(over.width);
    let height = 16u16.min(over.height);
    let area = centered(over, width, height);
    clear_modal(frame, area, theme);
    let title = if d.dialog.editing.is_some() {
        "ai-dialog-title-edit"
    } else {
        "ai-dialog-title-new"
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" {} ", t(title)))
        .title_style(theme.role(Role::Title))
        .title_bottom(Line::raw(format!(" {} ", t("ai-dialog-hint"))))
        .border_style(theme.role(Role::ModalBorder));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(dialog_lines(d, theme)), inner);
}
