//! Settings → AI in the window (ADR 0194): the shared model
//! (`norte_frontend::ai_settings`) plus what only this host holds — the
//! dialog's in-flight test and save — and their projection.

use norte_frontend::ai_settings::{
    AiRow, AiSection, Preset, ProviderDialog, TestState, provider_key_label, test_reason_key,
};
use norte_i18n::Lang;
use norte_proto::methods::AiKeyOrigin;

use crate::action::AiDialogForm;
use crate::bridge::clamp_display;
use crate::dto::{AiDialogView, AiPresetView, AiRowView};

/// The open provider dialog and what is on its way for it.
pub(crate) struct AiDialogState {
    pub(crate) dialog: ProviderDialog,
    /// Why Save was refused, as a Fluent key.
    pub(crate) error: Option<&'static str>,
    pub(crate) saving: bool,
    pub(crate) confirm_remove: bool,
    /// The edited provider has a key stored somewhere.
    pub(crate) key_stored: bool,
    /// Which test is current: a result for an older one is dropped.
    pub(crate) test_seq: u64,
    /// The test on its way. Aborted when the dialog goes, however it goes —
    /// that is what drops the backend call (cancel-on-drop).
    pub(crate) test_task: Option<tokio::task::AbortHandle>,
}

impl Drop for AiDialogState {
    fn drop(&mut self) {
        if let Some(t) = self.test_task.take() {
            t.abort();
        }
    }
}

impl AiDialogState {
    pub(crate) fn new(dialog: ProviderDialog, section: &AiSection) -> Self {
        let key_stored = dialog.editing.as_ref().is_some_and(|name| {
            section.status().providers.iter().any(|p| {
                p.name == *name && !matches!(p.key, AiKeyOrigin::Missing | AiKeyOrigin::Unreadable)
            })
        });
        Self {
            dialog,
            error: None,
            saving: false,
            confirm_remove: false,
            key_stored,
            test_seq: 0,
            test_task: None,
        }
    }

    /// Takes the fields as the screen has them. An empty key leaves the
    /// one typed before (the renderer clears its field after sending it).
    pub(crate) fn take_form(&mut self, form: AiDialogForm) {
        let d = &mut self.dialog;
        if d.editing.is_none() {
            d.name = form.name;
        }
        if d.base_url != form.base_url || d.model != form.model {
            d.test = TestState::Idle;
        }
        d.base_url = form.base_url;
        d.model = form.model;
        if !form.secret.is_empty() {
            d.set_key(form.secret);
            d.test = TestState::Idle;
        }
    }

    pub(crate) fn view(&self, lang: Lang) -> AiDialogView {
        let d = &self.dialog;
        let t = |k: &str| norte_i18n::t_in(lang, k);
        let (test, test_message, models) = match &d.test {
            TestState::Idle => ("idle", String::new(), Vec::new()),
            TestState::Running => ("running", t("ai-dialog-testing"), Vec::new()),
            TestState::Passed { models, .. } => (
                "passed",
                norte_i18n::ta_in(
                    lang,
                    "ai-dialog-test-ok",
                    &[("count", &models.len().to_string())],
                ),
                models.iter().map(|m| clamp_display(m.clone())).collect(),
            ),
            TestState::Failed(r) => ("failed", t(test_reason_key(*r)), Vec::new()),
        };
        AiDialogView {
            title: t(if d.editing.is_some() {
                "ai-dialog-title-edit"
            } else {
                "ai-dialog-title-new"
            }),
            presets: if d.editing.is_some() {
                Vec::new()
            } else {
                Preset::ALL
                    .iter()
                    .map(|p| AiPresetView {
                        key: preset_key(*p).to_owned(),
                        label: t(p.label_key()),
                        chosen: *p == d.preset,
                    })
                    .collect()
            },
            name: clamp_display(d.name.clone()),
            base_url: clamp_display(d.base_url.clone()),
            model: clamp_display(d.model.clone()),
            key_dots: d.key_display(),
            key_stored: self.key_stored,
            documents: d.documents,
            vision: d.vision,
            test: test.to_owned(),
            test_message,
            models,
            error: self.error.map(t),
            saving: self.saving,
            editing: d.editing.is_some(),
            confirm_remove: self.confirm_remove,
        }
    }
}

/// A preset's stable key on the bridge.
pub(crate) fn preset_key(p: Preset) -> &'static str {
    match p {
        Preset::Anthropic => "anthropic",
        Preset::OpenAi => "openai",
        Preset::Ollama => "ollama",
        Preset::Gemini => "gemini",
        Preset::Vertex => "vertex",
        Preset::OpenRouter => "openrouter",
        Preset::Mistral => "mistral",
        Preset::Groq => "groq",
        Preset::DeepSeek => "deepseek",
        Preset::Xai => "xai",
        Preset::LmStudio => "lmstudio",
        Preset::Other => "other",
    }
}

/// The preset a bridge key names.
pub(crate) fn preset_of(key: &str) -> Option<Preset> {
    Preset::ALL.iter().copied().find(|p| preset_key(*p) == key)
}

/// The section's rows, translated.
pub(crate) fn rows_view(section: &AiSection, lang: Lang) -> Vec<AiRowView> {
    let t = |k: &str| norte_i18n::t_in(lang, k);
    section
        .rows()
        .into_iter()
        .map(|row| match row {
            AiRow::Toggle { which, on } => AiRowView::Toggle {
                label: t(which.label_key()),
                on,
            },
            AiRow::Role { role, current } => AiRowView::Choice {
                label: t(role.label_key()),
                value: current.map_or_else(|| t("ai-role-none"), clamp_display),
            },
            AiRow::OutputCap(cap) => AiRowView::Choice {
                label: t("ai-row-output-cap"),
                value: cap.map_or_else(|| t("ai-output-cap-none"), |n| n.to_string()),
            },
            AiRow::Provider(p) => {
                let mut badges = Vec::new();
                if p.reads_documents {
                    badges.push(t("ai-badge-documents"));
                }
                if p.reads_images {
                    badges.push(t("ai-badge-vision"));
                }
                let (key, key_ok) = provider_key_label(&p);
                AiRowView::Provider {
                    name: clamp_display(p.name.clone()),
                    detail: clamp_display(format!("{} · {}", p.kind, p.model)),
                    key: t(key),
                    key_ok,
                    badges,
                }
            }
            AiRow::AddProvider => AiRowView::Add {
                label: t("ai-row-add-provider"),
            },
            AiRow::Consent(c) => {
                let (root, _) = norte_frontend::path_display(&c.root);
                let label = norte_i18n::ta_in(
                    lang,
                    "ai-row-consent",
                    &[
                        ("skill", &c.skill),
                        ("provider", &c.provider),
                        ("root", &root),
                    ],
                );
                AiRowView::Consent {
                    label: clamp_display(norte_encoding::mask_terminal_hazards(&label)),
                    hint: t("ai-consent-revoke-hint"),
                }
            }
        })
        .collect()
}
