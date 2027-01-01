//! Settings → AI as a model (ADR 0194): the section's rows and the
//! provider dialog, shared by the window and the terminal. Pure: what to
//! write and what to ask the daemon comes back as values; each frontend
//! runs them (`ai.secret_set` → [`AiWrite::apply`] → `ai.reload`).
//!
//! The section is built from `ai.status`, whose roles are RESOLVED names
//! (what each role uses after its fallbacks). Cycling a role writes an
//! explicit name, never the resolved one back.

use std::path::Path;

use crate::secret::TypedSecret;

use norte_proto::methods::{
    AiConsentInfo, AiConsentRevokeParams, AiProviderSpec, AiProviderStatus, AiProviderTestResult,
    AiStatusResult, AiTestReason, ai_provider_name_ok,
};

/// The two switches of `[ai]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiToggle {
    /// `[ai] enabled`.
    Enabled,
    /// `[ai] local_only`.
    LocalOnly,
}

impl AiToggle {
    fn key(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::LocalOnly => "local_only",
        }
    }

    /// Its label's Fluent key.
    #[must_use]
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Enabled => "ai-row-enabled",
            Self::LocalOnly => "ai-row-local-only",
        }
    }
}

/// A role a provider plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiRole {
    /// The assistant.
    Chat,
    /// Reading file content.
    Documents,
    /// Embeddings (semantic search).
    Embed,
}

impl AiRole {
    /// The `[ai]` key that names this role's provider.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Chat => "chat_provider",
            Self::Documents => "document_provider",
            Self::Embed => "embed_provider",
        }
    }

    /// Fluent id of its label.
    #[must_use]
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Chat => "ai-row-role-chat",
            Self::Documents => "ai-row-role-documents",
            Self::Embed => "ai-row-role-embed",
        }
    }
}

/// One row of the section, in painting order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiRow {
    /// A switch and its current value.
    Toggle {
        /// Which.
        which: AiToggle,
        /// Its value now.
        on: bool,
    },
    /// A role and the provider it resolves to (`None`: no provider).
    Role {
        /// Which role.
        role: AiRole,
        /// The resolved provider name.
        current: Option<String>,
    },
    /// `[ai] max_output_tokens` (`None`: each operation's own limit).
    OutputCap(Option<u32>),
    /// A declared provider.
    Provider(AiProviderStatus),
    /// "Add a provider…".
    AddProvider,
    /// A standing "always" grant for file content (ADR 0200); activating
    /// it takes it back.
    Consent(AiConsentInfo),
}

/// The output caps a row cycles through; `None` is "unset".
const OUTPUT_CAPS: [Option<u32>; 4] = [None, Some(1024), Some(4096), Some(16384)];

/// One change to `norte.toml`, in the order the plan lists them.
#[derive(Debug, Clone)]
pub enum AiWrite {
    /// Set `key` under the table `table` (`["ai"]`, `["ai","providers",n]`).
    Set {
        /// The table path.
        table: Vec<String>,
        /// The key.
        key: &'static str,
        /// The typed value.
        value: toml_edit::Value,
    },
    /// Remove `key` from `[ai]`.
    Unset {
        /// The key.
        key: &'static str,
    },
    /// Remove a whole table (a provider).
    RemoveTable {
        /// The table path.
        table: Vec<String>,
    },
    /// Remove `key` from the table at `table` (a provider's field).
    UnsetAt {
        /// The table path.
        table: Vec<String>,
        /// The key.
        key: &'static str,
    },
}

// `toml_edit::Value` has no `PartialEq`: two values are equal when they
// write the same TOML (decor aside).
impl PartialEq for AiWrite {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Set {
                    table: t1,
                    key: k1,
                    value: v1,
                },
                Self::Set {
                    table: t2,
                    key: k2,
                    value: v2,
                },
            ) => t1 == t2 && k1 == k2 && v1.to_string().trim() == v2.to_string().trim(),
            (Self::Unset { key: k1 }, Self::Unset { key: k2 }) => k1 == k2,
            (Self::RemoveTable { table: t1 }, Self::RemoveTable { table: t2 }) => t1 == t2,
            (Self::UnsetAt { table: t1, key: k1 }, Self::UnsetAt { table: t2, key: k2 }) => {
                t1 == t2 && k1 == k2
            }
            _ => false,
        }
    }
}

impl AiWrite {
    fn set(table: &[&str], key: &'static str, value: impl Into<toml_edit::Value>) -> Self {
        Self::Set {
            table: table.iter().map(|s| (*s).to_owned()).collect(),
            key,
            value: value.into(),
        }
    }

    /// Writes it into `dir`'s `norte.toml`. Blocking: call it off the
    /// async runtime, like every config write.
    ///
    /// # Errors
    /// What the config writer returns (lock, shape, I/O).
    pub fn apply(&self, dir: &Path) -> std::io::Result<()> {
        match self {
            Self::Set { table, key, value } => {
                let t: Vec<&str> = table.iter().map(String::as_str).collect();
                norte_config::persist_set_at(dir, &t, key, value.clone()).map(drop)
            }
            Self::Unset { key } => norte_config::persist_unset(dir, "ai", key).map(drop),
            Self::RemoveTable { table } => {
                let t: Vec<&str> = table.iter().map(String::as_str).collect();
                norte_config::persist_remove_table(dir, &t).map(drop)
            }
            Self::UnsetAt { table, key } => {
                let t: Vec<&str> = table.iter().map(String::as_str).collect();
                norte_config::persist_unset_at(dir, &t, key).map(drop)
            }
        }
    }
}

/// What activating a row asks the frontend to do.
#[derive(Debug, Clone, PartialEq)]
pub enum AiEffect {
    /// Apply these, then `ai.reload`.
    Write(Vec<AiWrite>),
    /// `ai.secret_forget(name)`, apply `writes` (the table and the roles
    /// that named it), then `ai.reload`.
    Remove {
        /// The provider.
        name: String,
        /// What to write.
        writes: Vec<AiWrite>,
    },
    /// Open the provider dialog.
    OpenDialog(Box<ProviderDialog>),
    /// `ai.consent_revoke`, then list the grants again.
    Revoke(AiConsentRevokeParams),
    /// Nothing.
    None,
}

/// A standing grant's row, translated: what it lets leave or run, where
/// to, and in which folder. Not masked: each frontend masks as it paints.
#[must_use]
pub fn consent_label(c: &AiConsentInfo, lang: norte_i18n::Lang) -> String {
    let (root, _) = crate::path_display(&c.root);
    if c.kind == norte_proto::methods::AiConsentKind::Command {
        return norte_i18n::ta_in(
            lang,
            "ai-row-consent-command",
            &[
                ("program", &c.program),
                ("provider", &c.provider),
                ("root", &root),
            ],
        );
    }
    norte_i18n::ta_in(
        lang,
        "ai-row-consent",
        &[
            ("skill", &c.skill),
            ("provider", &c.provider),
            ("root", &root),
        ],
    )
}

/// The AI section, from `ai.status` and `ai.consents`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSection {
    // Boxed: the section rides in the window host's futures, which clippy
    // bounds (`large_futures`).
    status: Box<AiStatusResult>,
    consents: Vec<AiConsentInfo>,
}

impl AiSection {
    /// The section as the daemon has `[ai]` loaded.
    #[must_use]
    pub fn from_status(status: &AiStatusResult) -> Self {
        Self {
            status: Box::new(status.clone()),
            consents: Vec::new(),
        }
    }

    /// A newer `ai.status`; the grants listed stay.
    pub fn set_status(&mut self, status: &AiStatusResult) {
        *self.status = status.clone();
    }

    /// What `ai.consents` answered.
    pub fn set_consents(&mut self, consents: Vec<AiConsentInfo>) {
        self.consents = consents;
    }

    /// The status it was built from.
    #[must_use]
    pub fn status(&self) -> &AiStatusResult {
        &self.status
    }

    /// The rows, in painting order.
    #[must_use]
    pub fn rows(&self) -> Vec<AiRow> {
        let s = &self.status;
        let mut rows = vec![
            AiRow::Toggle {
                which: AiToggle::Enabled,
                on: s.enabled,
            },
            AiRow::Toggle {
                which: AiToggle::LocalOnly,
                on: s.local_only,
            },
            AiRow::Role {
                role: AiRole::Chat,
                current: s.chat.clone(),
            },
            AiRow::Role {
                role: AiRole::Documents,
                current: s.documents.clone(),
            },
            AiRow::Role {
                role: AiRole::Embed,
                current: s.embed.clone(),
            },
            AiRow::OutputCap(s.max_output_tokens),
        ];
        rows.extend(s.providers.iter().cloned().map(AiRow::Provider));
        rows.push(AiRow::AddProvider);
        rows.extend(self.consents.iter().cloned().map(AiRow::Consent));
        rows
    }

    fn names(&self) -> Vec<String> {
        self.status
            .providers
            .iter()
            .map(|p| p.name.clone())
            .collect()
    }

    /// A setting that makes the AI refuse every request, as a Fluent key:
    /// "local models only" with the assistant's provider in the cloud.
    #[must_use]
    pub fn conflict(&self) -> Option<&'static str> {
        let chat = self.current(AiRole::Chat)?;
        let cloud = self
            .status
            .providers
            .iter()
            .any(|p| &p.name == chat && !p.is_local);
        (self.status.local_only && cloud).then_some("ai-conflict-local-only")
    }

    fn current(&self, role: AiRole) -> Option<&String> {
        match role {
            AiRole::Chat => self.status.chat.as_ref(),
            AiRole::Documents => self.status.documents.as_ref(),
            AiRole::Embed => self.status.embed.as_ref(),
        }
    }

    /// Activating row `row` (Enter, a click).
    #[must_use]
    pub fn activate(&self, row: usize) -> AiEffect {
        match self.rows().into_iter().nth(row) {
            Some(AiRow::Toggle { which, on }) => {
                AiEffect::Write(vec![AiWrite::set(&["ai"], which.key(), !on)])
            }
            Some(AiRow::Role { role, .. }) => self.cycle_role(role, 1),
            Some(AiRow::OutputCap(now)) => Self::cycle_cap(now),
            Some(AiRow::Provider(p)) => AiEffect::OpenDialog(Box::new(ProviderDialog::edit(&p))),
            Some(AiRow::AddProvider) => {
                AiEffect::OpenDialog(Box::new(ProviderDialog::new(Preset::Anthropic)))
            }
            Some(AiRow::Consent(c)) => AiEffect::Revoke(AiConsentRevokeParams {
                skill: c.skill,
                provider: c.provider,
                root: c.root,
                kind: c.kind,
                program: c.program,
            }),
            None => AiEffect::None,
        }
    }

    fn cycle_cap(now: Option<u32>) -> AiEffect {
        let i = OUTPUT_CAPS.iter().position(|c| *c == now).unwrap_or(0);
        let next = OUTPUT_CAPS[(i + 1) % OUTPUT_CAPS.len()];
        AiEffect::Write(vec![match next {
            Some(n) => AiWrite::set(&["ai"], "max_output_tokens", i64::from(n)),
            None => AiWrite::Unset {
                key: "max_output_tokens",
            },
        }])
    }

    /// The next provider for `role`, `delta` steps through the providers'
    /// names then "none" (unset).
    #[must_use]
    pub fn cycle_role(&self, role: AiRole, delta: i32) -> AiEffect {
        let mut options: Vec<Option<String>> = self.names().into_iter().map(Some).collect();
        options.push(None);
        let len = i64::try_from(options.len()).unwrap_or(1);
        let now = self.current(role).cloned();
        let at = options
            .iter()
            .position(|o| *o == now)
            .unwrap_or(options.len() - 1);
        let at = i64::try_from(at).unwrap_or(0);
        let next = usize::try_from((at + i64::from(delta)).rem_euclid(len)).unwrap_or(0);
        AiEffect::Write(vec![match &options[next] {
            Some(name) => AiWrite::set(&["ai"], role.key(), name.as_str()),
            None => AiWrite::Unset { key: role.key() },
        }])
    }

    /// Removing the provider at row `row`: its table, its key, and every
    /// role that names it explicitly.
    #[must_use]
    pub fn remove(&self, row: usize) -> AiEffect {
        let Some(AiRow::Provider(p)) = self.rows().into_iter().nth(row) else {
            return AiEffect::None;
        };
        let mut writes = vec![AiWrite::RemoveTable {
            table: provider_table(&p.name),
        }];
        for role in [AiRole::Chat, AiRole::Documents, AiRole::Embed] {
            if self.current(role) == Some(&p.name) {
                writes.push(AiWrite::Unset { key: role.key() });
            }
        }
        // The rename role is not shown but can still name it.
        writes.push(AiWrite::Unset {
            key: "rename_provider",
        });
        AiEffect::Remove {
            name: p.name,
            writes,
        }
    }
}

fn provider_table(name: &str) -> Vec<String> {
    vec!["ai".to_owned(), "providers".to_owned(), name.to_owned()]
}

/// Where a new provider starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Anthropic's API.
    Anthropic,
    /// `OpenAI`'s API, through `openai-compat`.
    OpenAi,
    /// A local Ollama.
    Ollama,
    /// Google's Gemini through AI Studio's OpenAI-compatible endpoint.
    Gemini,
    /// Google Cloud's Vertex AI: no key, a `gcloud` access token.
    Vertex,
    /// `OpenRouter`: many vendors' models behind one key.
    OpenRouter,
    /// Mistral AI.
    Mistral,
    /// Groq.
    Groq,
    /// `DeepSeek`.
    DeepSeek,
    /// xAI (Grok).
    Xai,
    /// LM Studio's local server.
    LmStudio,
    /// Any `openai-compat` server: the URL is required.
    Other,
}

/// Vertex AI's endpoint, project and region in the path; `PROJECT-ID` is
/// what the reader replaces (the `global` region serves every Gemini).
const VERTEX_ENDPOINT: &str =
    "https://aiplatform.googleapis.com/v1/projects/PROJECT-ID/locations/global/endpoints/openapi";

impl Preset {
    /// All of them, in the order the dialog cycles.
    pub const ALL: [Self; 12] = [
        Self::Anthropic,
        Self::OpenAi,
        Self::Gemini,
        Self::Vertex,
        Self::OpenRouter,
        Self::Mistral,
        Self::Groq,
        Self::DeepSeek,
        Self::Xai,
        Self::Ollama,
        Self::LmStudio,
        Self::Other,
    ];

    /// Fluent id of its label.
    #[must_use]
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Anthropic => "ai-dialog-preset-anthropic",
            Self::OpenAi => "ai-dialog-preset-openai",
            Self::Ollama => "ai-dialog-preset-ollama",
            Self::Gemini => "ai-dialog-preset-gemini",
            Self::Vertex => "ai-dialog-preset-vertex",
            Self::OpenRouter => "ai-dialog-preset-openrouter",
            Self::Mistral => "ai-dialog-preset-mistral",
            Self::Groq => "ai-dialog-preset-groq",
            Self::DeepSeek => "ai-dialog-preset-deepseek",
            Self::Xai => "ai-dialog-preset-xai",
            Self::LmStudio => "ai-dialog-preset-lmstudio",
            Self::Other => "ai-dialog-preset-other",
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::Ollama => "ollama",
            Self::Vertex => "vertex",
            _ => "openai-compat",
        }
    }

    /// The name and the base URL a new provider of this preset starts with.
    fn defaults(self) -> (&'static str, &'static str) {
        match self {
            Self::Anthropic => ("anthropic", ""),
            Self::OpenAi => ("openai", "https://api.openai.com"),
            Self::Ollama => ("local", "http://127.0.0.1:11434"),
            Self::Gemini => (
                "gemini",
                "https://generativelanguage.googleapis.com/v1beta/openai",
            ),
            Self::Vertex => ("vertex", VERTEX_ENDPOINT),
            Self::OpenRouter => ("openrouter", "https://openrouter.ai/api/v1"),
            Self::Mistral => ("mistral", "https://api.mistral.ai/v1"),
            Self::Groq => ("groq", "https://api.groq.com/openai/v1"),
            Self::DeepSeek => ("deepseek", "https://api.deepseek.com/v1"),
            Self::Xai => ("xai", "https://api.x.ai/v1"),
            Self::LmStudio => ("lmstudio", "http://127.0.0.1:1234/v1"),
            Self::Other => ("", ""),
        }
    }

    /// The preset a saved provider came from: by kind, then by its base URL
    /// among the hosted `openai-compat` ones.
    fn of(kind: &str, base_url: Option<&str>) -> Self {
        match kind {
            "anthropic" => Self::Anthropic,
            "ollama" => Self::Ollama,
            "vertex" => Self::Vertex,
            _ => {
                let base = base_url.unwrap_or_default().trim_end_matches('/');
                Self::ALL
                    .into_iter()
                    .filter(|p| p.kind() == "openai-compat" && *p != Self::Other)
                    .find(|p| p.defaults().1 == base)
                    .unwrap_or(Self::Other)
            }
        }
    }
}

/// Why a dialog cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogError {
    /// The name is not `[a-z0-9_-]{1,32}`.
    BadName,
    /// Another provider already has it.
    NameTaken,
    /// `openai-compat` with no URL.
    NeedsBaseUrl,
    /// Vertex AI's endpoint still says `PROJECT-ID`.
    NeedsProject,
    /// No model.
    NeedsModel,
}

impl DialogError {
    /// Fluent id of its message.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::BadName => "ai-dialog-error-bad-name",
            Self::NameTaken => "ai-dialog-error-name-taken",
            Self::NeedsBaseUrl => "ai-dialog-error-needs-base-url",
            Self::NeedsProject => "ai-dialog-error-needs-project",
            Self::NeedsModel => "ai-dialog-error-needs-model",
        }
    }
}

/// The last test of the dialog's provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestState {
    /// Not tested.
    Idle,
    /// Asked, no answer yet.
    Running,
    /// It answered.
    Passed {
        /// Its models, by id.
        models: Vec<String>,
        /// It reads PDFs and documents.
        reads_documents: bool,
        /// It reads images.
        reads_images: bool,
        /// It runs on this machine or the LAN.
        is_local: bool,
    },
    /// It did not.
    Failed(AiTestReason),
}

/// What saving runs, in order: `ai.secret_set` (if `secret`), the writes,
/// `ai.reload`; then, if `ask_enable`, offer to turn AI on.
#[derive(Clone, PartialEq)]
pub struct SavePlan {
    /// The key to store, trimmed; `None` keeps the stored one.
    pub secret: Option<String>,
    /// The provider's table, written whole.
    pub writes: Vec<AiWrite>,
    /// The first provider while AI is off: offer to turn it on.
    pub ask_enable: bool,
}

impl std::fmt::Debug for SavePlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SavePlan")
            .field("secret", &self.secret.as_ref().map(|_| "<redacted>"))
            .field("writes", &self.writes)
            .field("ask_enable", &self.ask_enable)
            .finish()
    }
}

/// Adding or editing one provider.
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderDialog {
    /// The preset it started from.
    pub preset: Preset,
    /// `Some(name)` when editing: the name is then fixed (renaming is
    /// removing and adding).
    pub editing: Option<String>,
    /// The provider's name.
    pub name: String,
    /// The provider's kind (`anthropic`, `openai-compat`, `ollama`).
    pub kind: String,
    /// Its URL; empty is "the kind's default".
    pub base_url: String,
    /// Its model.
    pub model: String,
    /// The key typed in; blank keeps the stored one. Never displayed;
    /// zeroized on drop, with no reallocation leftovers.
    key: TypedSecret,
    /// Override: reads documents.
    pub documents: Option<bool>,
    /// Override: reads images.
    pub vision: Option<bool>,
    /// The last test.
    pub test: TestState,
    /// [`Self::cycle_documents`] / [`Self::cycle_vision`] were used: only
    /// then does an edit write the override (the status cannot show one).
    touched: (bool, bool),
}

impl std::fmt::Debug for ProviderDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderDialog")
            .field("preset", &self.preset)
            .field("editing", &self.editing)
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("key", &self.key_display())
            .field("documents", &self.documents)
            .field("vision", &self.vision)
            .field("test", &self.test)
            .field("touched", &self.touched)
            .finish()
    }
}

impl ProviderDialog {
    /// A new provider from `preset`'s defaults.
    #[must_use]
    pub fn new(preset: Preset) -> Self {
        let (name, base_url) = preset.defaults();
        Self {
            preset,
            editing: None,
            name: name.to_owned(),
            kind: preset.kind().to_owned(),
            base_url: base_url.to_owned(),
            model: String::new(),
            key: TypedSecret::default(),
            documents: None,
            vision: None,
            test: TestState::Idle,
            touched: (false, false),
        }
    }

    /// Editing an existing provider. The overrides start unset: the status
    /// says what it reads, not whether that was written — so an edit leaves
    /// them alone unless they are cycled ([`Self::save_plan`]).
    #[must_use]
    pub fn edit(p: &AiProviderStatus) -> Self {
        let preset = Preset::of(&p.kind, p.base_url.as_deref());
        Self {
            preset,
            editing: Some(p.name.clone()),
            name: p.name.clone(),
            kind: p.kind.clone(),
            base_url: p.base_url.clone().unwrap_or_default(),
            model: p.model.clone(),
            key: TypedSecret::default(),
            documents: None,
            vision: None,
            test: TestState::Idle,
            touched: (false, false),
        }
    }

    /// Reads PDFs: kind decides → yes → no → kind decides.
    pub fn cycle_documents(&mut self) {
        self.documents = cycle_tri(self.documents);
        self.touched.0 = true;
    }

    /// Reads images, the same cycle.
    pub fn cycle_vision(&mut self) {
        self.vision = cycle_tri(self.vision);
        self.touched.1 = true;
    }

    /// Switches preset, keeping what was typed into the name, the model
    /// and the key. Not while editing: the kind of a saved provider is its
    /// identity for the stored key (ADR 0194).
    pub fn set_preset(&mut self, preset: Preset) {
        if self.editing.is_some() {
            return;
        }
        let fresh = Self::new(preset);
        if Preset::ALL.iter().any(|p| Self::new(*p).name == self.name) {
            self.name = fresh.name;
        }
        self.preset = preset;
        self.kind = fresh.kind;
        self.base_url = fresh.base_url;
        self.test = TestState::Idle;
    }

    /// Types `key` into the key field.
    pub fn set_key(&mut self, key: String) {
        let mut key = zeroize::Zeroizing::new(key);
        self.key.set(&key);
        key.clear();
    }

    /// One more character typed into the key (a terminal types it key by
    /// key; the key itself is never read back).
    pub fn push_key_char(&mut self, c: char) {
        self.key.push(c);
        self.test = TestState::Idle;
    }

    /// Takes the last typed character off the key.
    pub fn pop_key_char(&mut self) {
        self.key.pop();
        self.test = TestState::Idle;
    }

    /// The key field as it may be shown: one dot per character, at most
    /// eight — never a character of the key.
    #[must_use]
    pub fn key_display(&self) -> String {
        "•".repeat(self.key.chars().min(8))
    }

    /// Can it be saved, given the names already taken?
    ///
    /// # Errors
    /// The first problem, in field order.
    pub fn validate(&self, existing: &[String]) -> Result<(), DialogError> {
        let name = self.name.trim();
        if !ai_provider_name_ok(name) {
            return Err(DialogError::BadName);
        }
        if self.editing.is_none() && existing.iter().any(|n| n == name) {
            return Err(DialogError::NameTaken);
        }
        if matches!(self.kind.as_str(), "openai-compat" | "vertex")
            && self.base_url.trim().is_empty()
        {
            return Err(DialogError::NeedsBaseUrl);
        }
        if self.kind == "vertex" && self.base_url.contains("PROJECT-ID") {
            return Err(DialogError::NeedsProject);
        }
        if self.model.trim().is_empty() {
            return Err(DialogError::NeedsModel);
        }
        Ok(())
    }

    fn typed_key(&self) -> Option<String> {
        let k = self.key.expose().trim();
        (!k.is_empty()).then(|| k.to_owned())
    }

    fn spec(&self) -> AiProviderSpec {
        let base = self.base_url.trim();
        AiProviderSpec {
            name: self.name.trim().to_owned(),
            kind: self.kind.clone(),
            model: self.model.trim().to_owned(),
            base_url: (!base.is_empty()).then(|| base.to_owned()),
            documents: self.documents,
            vision: self.vision,
        }
    }

    /// What `ai.provider_test` takes: the spec, and the typed key (`None`:
    /// the daemon uses the stored one, if this is where it goes).
    #[must_use]
    pub fn test_request(&self) -> (AiProviderSpec, Option<String>) {
        (self.spec(), self.typed_key())
    }

    /// The answer to the test — only while one is running: an answer that
    /// arrives after the key or the provider changed belongs to a form
    /// that no longer exists, and would vouch for a key nobody tested.
    pub fn apply_test(&mut self, r: &AiProviderTestResult) {
        if self.test != TestState::Running {
            return;
        }
        self.test = match r {
            AiProviderTestResult::Ok {
                models,
                reads_documents,
                reads_images,
                is_local,
            } => TestState::Passed {
                models: models.iter().map(|m| m.id.clone()).collect(),
                reads_documents: *reads_documents,
                reads_images: *reads_images,
                is_local: *is_local,
            },
            AiProviderTestResult::Failed { reason } => TestState::Failed(*reason),
            AiProviderTestResult::Unknown => TestState::Failed(AiTestReason::Unknown),
        };
    }

    /// Picks the `i`-th model the test listed.
    pub fn pick_model(&mut self, i: usize) {
        if let TestState::Passed { models, .. } = &self.test
            && let Some(m) = models.get(i)
        {
            self.model.clone_from(m);
        }
    }

    /// What saving runs, if it can be saved.
    ///
    /// # Errors
    /// [`Self::validate`]'s.
    pub fn save_plan(&self, section: &AiSection) -> Result<SavePlan, DialogError> {
        let names = section.names();
        self.validate(&names)?;
        let spec = self.spec();
        let table = provider_table(&spec.name);
        let t: Vec<&str> = table.iter().map(String::as_str).collect();
        let editing = self.editing.is_some();
        let unset = |key| AiWrite::UnsetAt {
            table: table.clone(),
            key,
        };
        let mut writes = Vec::new();
        // A new provider is written whole (a stale table of that name must
        // not leak into it); an edit writes its fields and nothing else,
        // because the overrides it was not shown must survive it.
        if !editing {
            writes.push(AiWrite::RemoveTable {
                table: table.clone(),
            });
        }
        writes.push(AiWrite::set(&t, "kind", spec.kind.as_str()));
        writes.push(AiWrite::set(&t, "model", spec.model.as_str()));
        match &spec.base_url {
            Some(url) => writes.push(AiWrite::set(&t, "base_url", url.as_str())),
            None if editing => writes.push(unset("base_url")),
            None => {}
        }
        for (key, value, touched) in [
            ("documents", spec.documents, self.touched.0),
            ("vision", spec.vision, self.touched.1),
        ] {
            match value {
                Some(v) if touched || !editing => writes.push(AiWrite::set(&t, key, v)),
                None if touched && editing => writes.push(unset(key)),
                _ => {}
            }
        }
        let first = names.is_empty();
        Ok(SavePlan {
            secret: self.typed_key(),
            writes,
            ask_enable: first && !section.status.enabled,
        })
    }
}

/// Fluent id for an `ai.secret_set` that failed. The daemon answers
/// "provider unavailable" when neither the keyring nor `secrets.age` (no
/// passphrase) can take the key; that sentence names the way out.
#[must_use]
pub fn key_store_error_key(e: &norte_proto::Error) -> &'static str {
    match e {
        norte_proto::Error::ProviderUnavailable { .. } => "ai-key-store-failed",
        _ => crate::error::error_key(e),
    }
}

/// `None` → yes → no → `None`.
fn cycle_tri(v: Option<bool>) -> Option<bool> {
    match v {
        None => Some(true),
        Some(true) => Some(false),
        Some(false) => None,
    }
}

/// Fluent id of a test failure's reason. Exhaustive on purpose: a new
/// reason does not compile until it has a sentence.
#[must_use]
pub fn test_reason_key(r: AiTestReason) -> &'static str {
    match r {
        AiTestReason::Auth => "ai-test-reason-auth",
        AiTestReason::Network => "ai-test-reason-network",
        AiTestReason::Timeout => "ai-test-reason-timeout",
        AiTestReason::NotFound => "ai-test-reason-not-found",
        AiTestReason::Protocol => "ai-test-reason-protocol",
        AiTestReason::RateLimited => "ai-test-reason-rate-limited",
        AiTestReason::KeyUnreadable => "ai-test-reason-key-unreadable",
        AiTestReason::Other => "ai-test-reason-other",
        AiTestReason::Unknown => "ai-test-reason-unknown",
    }
}

/// What a provider row says about its key, and whether that is fine: a kind
/// that takes none (Ollama, Vertex AI through `gcloud`, a server on this
/// machine) "needs none" instead of reading as missing.
#[must_use]
pub fn provider_key_label(p: &AiProviderStatus) -> (&'static str, bool) {
    use norte_proto::methods::AiKeyOrigin as K;
    let keyless =
        matches!(p.kind.as_str(), "ollama" | "vertex") || (p.kind == "openai-compat" && p.is_local);
    match p.key {
        K::Missing if keyless => ("ai-key-origin-not-needed", true),
        k => (key_origin_key(k), !matches!(k, K::Missing | K::Unreadable)),
    }
}

/// Fluent id of where a key lives. Exhaustive, like [`test_reason_key`].
#[must_use]
pub fn key_origin_key(o: norte_proto::methods::AiKeyOrigin) -> &'static str {
    use norte_proto::methods::AiKeyOrigin as K;
    match o {
        K::Missing => "ai-key-origin-missing",
        K::Unreadable => "ai-key-origin-unreadable",
        K::Env => "ai-key-origin-env",
        K::Keyring => "ai-key-origin-keyring",
        K::Age => "ai-key-origin-age",
        K::Unknown => "ai-key-origin-unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use norte_proto::methods::{AiKeyOrigin, AiModel};

    fn provider(name: &str) -> AiProviderStatus {
        AiProviderStatus {
            name: name.into(),
            kind: "anthropic".into(),
            model: "m".into(),
            base_url: None,
            is_local: false,
            reads_documents: true,
            reads_images: true,
            key: AiKeyOrigin::Keyring,
        }
    }

    fn status(names: &[&str]) -> AiStatusResult {
        AiStatusResult {
            enabled: false,
            local_only: false,
            chat: None,
            documents: None,
            embed: None,
            max_output_tokens: None,
            providers: names.iter().map(|n| provider(n)).collect(),
        }
    }

    fn ready(preset: Preset) -> ProviderDialog {
        let mut d = ProviderDialog::new(preset);
        d.model = "m".into();
        d
    }

    /// ADR 0201: a command grant says which program it lets run, and
    /// revoking it names its kind and program.
    #[test]
    fn a_command_grant_row_names_the_program() {
        let mut s = AiSection::from_status(&status(&["work"]));
        let grant = norte_proto::methods::AiConsentInfo {
            skill: String::new(),
            provider: "work".into(),
            root: norte_proto::VPath::parse("file:///casa").expect("vpath"),
            granted_ms: 1,
            kind: norte_proto::methods::AiConsentKind::Command,
            program: "img2pdf".into(),
        };
        let label = consent_label(&grant, norte_i18n::Lang::En);
        for want in ["img2pdf", "work", "/casa"] {
            assert!(label.contains(want), "{want} in {label}");
        }
        assert_ne!(
            label,
            consent_label(
                &norte_proto::methods::AiConsentInfo {
                    kind: norte_proto::methods::AiConsentKind::Content,
                    ..grant.clone()
                },
                norte_i18n::Lang::En
            )
        );
        s.set_consents(vec![grant.clone()]);
        let at = s
            .rows()
            .iter()
            .position(|r| matches!(r, AiRow::Consent(_)))
            .expect("listed");
        match s.activate(at) {
            AiEffect::Revoke(p) => assert_eq!(
                (p.kind, p.program.as_str()),
                (norte_proto::methods::AiConsentKind::Command, "img2pdf")
            ),
            other => panic!("expected Revoke, got {other:?}"),
        }
    }

    /// ADR 0200: the standing grants are rows after the providers, they
    /// survive a status refresh, and Enter on one takes it back.
    #[test]
    fn a_consent_is_a_row_and_enter_revokes_it() {
        let mut s = AiSection::from_status(&status(&["work"]));
        let grant = norte_proto::methods::AiConsentInfo {
            skill: "read".into(),
            provider: "work".into(),
            root: norte_proto::VPath::parse("file:///casa").expect("vpath"),
            granted_ms: 1,
            kind: norte_proto::methods::AiConsentKind::Content,
            program: String::new(),
        };
        s.set_consents(vec![grant.clone()]);
        s.set_status(&status(&["work", "home"]));
        let rows = s.rows();
        let at = rows
            .iter()
            .position(|r| matches!(r, AiRow::Consent(c) if *c == grant))
            .expect("listed");
        assert!(
            at > rows
                .iter()
                .position(|r| *r == AiRow::AddProvider)
                .expect("add")
        );
        match s.activate(at) {
            AiEffect::Revoke(p) => {
                assert_eq!(
                    (p.skill, p.provider, p.root),
                    (grant.skill, grant.provider, grant.root)
                );
            }
            other => panic!("expected Revoke, got {other:?}"),
        }
    }

    #[test]
    fn the_first_provider_asks_to_enable_ai() {
        let empty = AiSection::from_status(&status(&[]));
        let plan = ready(Preset::Anthropic).save_plan(&empty).expect("saves");
        assert!(plan.ask_enable);
        let one = AiSection::from_status(&status(&["work"]));
        let plan = ready(Preset::Anthropic).save_plan(&one).expect("saves");
        assert!(!plan.ask_enable);
        let mut on = status(&[]);
        on.enabled = true;
        let plan = ready(Preset::Anthropic)
            .save_plan(&AiSection::from_status(&on))
            .expect("saves");
        assert!(!plan.ask_enable, "AI already on");
    }

    /// RF 4: a role left naming a removed provider would make the next
    /// reload fail on a dangling name.
    #[test]
    fn removing_a_provider_clears_the_roles_that_name_it() {
        let mut s = status(&["home", "work"]);
        s.chat = Some("work".into());
        s.documents = Some("work".into());
        s.embed = Some("home".into());
        let section = AiSection::from_status(&s);
        let row = section
            .rows()
            .iter()
            .position(|r| matches!(r, AiRow::Provider(p) if p.name == "work"))
            .expect("row");
        let AiEffect::Remove { name, writes } = section.remove(row) else {
            panic!("not a removal");
        };
        assert_eq!(name, "work");
        assert!(writes.contains(&AiWrite::RemoveTable {
            table: provider_table("work")
        }));
        assert!(writes.contains(&AiWrite::Unset {
            key: "chat_provider"
        }));
        assert!(writes.contains(&AiWrite::Unset {
            key: "document_provider"
        }));
        assert!(!writes.contains(&AiWrite::Unset {
            key: "embed_provider"
        }));
    }

    #[test]
    fn a_name_outside_the_charset_is_refused() {
        let existing = vec!["work".to_owned()];
        for bad in ["mi proveedor", "a.b", "", &"x".repeat(33)] {
            let mut d = ready(Preset::Anthropic);
            d.name = bad.to_owned();
            assert_eq!(d.validate(&existing), Err(DialogError::BadName), "{bad:?}");
        }
        let mut d = ready(Preset::Anthropic);
        d.name = "work-2".into();
        assert_eq!(d.validate(&existing), Ok(()));
        d.name = "work".into();
        assert_eq!(d.validate(&existing), Err(DialogError::NameTaken));
    }

    #[test]
    fn other_needs_a_base_url() {
        let mut d = ready(Preset::Other);
        d.name = "lan".into();
        assert_eq!(d.validate(&[]), Err(DialogError::NeedsBaseUrl));
        d.base_url = "http://gpu.lan:8000".into();
        assert_eq!(d.validate(&[]), Ok(()));
    }

    #[test]
    fn the_openai_preset_writes_openai_compat() {
        let plan = ready(Preset::OpenAi)
            .save_plan(&AiSection::from_status(&status(&[])))
            .expect("saves");
        let t = provider_table("openai");
        assert!(plan.writes.contains(&AiWrite::Set {
            table: t.clone(),
            key: "kind",
            value: "openai-compat".into(),
        }));
        assert!(plan.writes.contains(&AiWrite::Set {
            table: t,
            key: "base_url",
            value: "https://api.openai.com".into(),
        }));
    }

    /// The hosted services are presets over `openai-compat` with their API
    /// root, Vertex AI is its own kind; each one is recognised again when a
    /// saved provider is edited.
    #[test]
    fn the_hosted_presets_write_their_kind_and_root_and_come_back() {
        for (preset, kind, base) in [
            (
                Preset::OpenRouter,
                "openai-compat",
                "https://openrouter.ai/api/v1",
            ),
            (
                Preset::Gemini,
                "openai-compat",
                "https://generativelanguage.googleapis.com/v1beta/openai",
            ),
            (
                Preset::Mistral,
                "openai-compat",
                "https://api.mistral.ai/v1",
            ),
            (
                Preset::Groq,
                "openai-compat",
                "https://api.groq.com/openai/v1",
            ),
            (
                Preset::DeepSeek,
                "openai-compat",
                "https://api.deepseek.com/v1",
            ),
            (Preset::Xai, "openai-compat", "https://api.x.ai/v1"),
            (
                Preset::LmStudio,
                "openai-compat",
                "http://127.0.0.1:1234/v1",
            ),
        ] {
            let d = ready(preset);
            assert_eq!(
                (d.kind.as_str(), d.base_url.as_str()),
                (kind, base),
                "{preset:?}"
            );
            let mut saved = provider("p");
            saved.kind = kind.into();
            saved.base_url = Some(base.into());
            assert_eq!(ProviderDialog::edit(&saved).preset, preset, "{preset:?}");
        }
    }

    /// Vertex AI: the project travels in the endpoint, so the placeholder
    /// must be replaced before saving; no key is asked for.
    #[test]
    fn vertex_needs_its_project_in_the_endpoint() {
        let section = AiSection::from_status(&status(&[]));
        let mut d = ready(Preset::Vertex);
        assert_eq!(d.kind, "vertex");
        assert!(d.base_url.contains("PROJECT-ID"), "{}", d.base_url);
        assert_eq!(d.validate(&[]), Err(DialogError::NeedsProject));
        d.base_url = d.base_url.replace("PROJECT-ID", "my-proj");
        let plan = d.save_plan(&section).expect("saves");
        assert_eq!(plan.secret, None);
        let mut saved = provider("vertex");
        saved.kind = "vertex".into();
        assert_eq!(ProviderDialog::edit(&saved).preset, Preset::Vertex);
    }

    /// A provider that takes no key — Ollama, Vertex AI (gcloud) or a
    /// server on this machine — does not read "no key" as if something were
    /// missing; a cloud one with none still does.
    #[test]
    fn a_keyless_kind_says_it_needs_none() {
        let mut p = provider("x");
        p.key = AiKeyOrigin::Missing;
        assert_eq!(provider_key_label(&p), ("ai-key-origin-missing", false));
        for kind in ["ollama", "vertex"] {
            p.kind = kind.into();
            assert_eq!(
                provider_key_label(&p),
                ("ai-key-origin-not-needed", true),
                "{kind}"
            );
        }
        p.kind = "openai-compat".into();
        p.is_local = true;
        assert_eq!(provider_key_label(&p), ("ai-key-origin-not-needed", true));
        p.key = AiKeyOrigin::Keyring;
        assert_eq!(provider_key_label(&p), ("ai-key-origin-keyring", true));
    }

    /// "Local models only" with the assistant on a cloud provider: every
    /// request is refused, and the section says so before the chat does.
    #[test]
    fn local_only_with_a_cloud_assistant_is_flagged() {
        let mut s = status(&["cloud"]);
        s.chat = Some("cloud".into());
        assert_eq!(AiSection::from_status(&s).conflict(), None);
        s.local_only = true;
        assert_eq!(
            AiSection::from_status(&s).conflict(),
            Some("ai-conflict-local-only")
        );
        s.providers[0].is_local = true;
        assert_eq!(AiSection::from_status(&s).conflict(), None);
    }

    #[test]
    fn a_blank_key_on_edit_keeps_the_stored_one() {
        let section = AiSection::from_status(&status(&["work"]));
        let mut d = ProviderDialog::edit(&provider("work"));
        d.set_key("   ".into());
        assert_eq!(d.save_plan(&section).expect("saves").secret, None);
        assert_eq!(d.test_request().1, None);
        d.set_key(" sk-1\n".into());
        assert_eq!(
            d.save_plan(&section).expect("saves").secret.as_deref(),
            Some("sk-1")
        );
    }

    /// Editing writes the fields, not the table: an override the status
    /// cannot show (`vision = true` on a llava model) survives a model change
    /// or a key rotation.
    #[test]
    fn editing_keeps_the_overrides_it_did_not_touch() {
        let section = AiSection::from_status(&status(&["work"]));
        let mut d = ProviderDialog::edit(&provider("work"));
        d.model = "m2".into();
        let writes = d.save_plan(&section).expect("saves").writes;
        assert!(
            !writes
                .iter()
                .any(|w| matches!(w, AiWrite::RemoveTable { .. })),
            "{writes:?}"
        );
        assert!(
            !writes.iter().any(|w| matches!(
                w,
                AiWrite::Set {
                    key: "documents" | "vision",
                    ..
                } | AiWrite::UnsetAt {
                    key: "documents" | "vision",
                    ..
                }
            )),
            "{writes:?}"
        );
        assert!(writes.contains(&AiWrite::set(&["ai", "providers", "work"], "model", "m2")));
    }

    /// An override cycled back to "as its kind says" is removed, not left.
    #[test]
    fn editing_clears_an_override_cycled_back_to_auto() {
        let section = AiSection::from_status(&status(&["work"]));
        let mut d = ProviderDialog::edit(&provider("work"));
        for _ in 0..3 {
            d.cycle_vision();
        }
        assert_eq!(d.vision, None);
        let writes = d.save_plan(&section).expect("saves").writes;
        assert!(
            writes.contains(&AiWrite::UnsetAt {
                table: vec!["ai".into(), "providers".into(), "work".into()],
                key: "vision",
            }),
            "{writes:?}"
        );
    }

    /// A key the daemon could not store says where it would have gone and
    /// what is missing — not the generic "location unavailable".
    #[test]
    fn a_refused_key_store_says_what_to_do() {
        let e = norte_proto::Error::ProviderUnavailable { retryable: false };
        assert_eq!(key_store_error_key(&e), "ai-key-store-failed");
        let other = norte_proto::Error::PolicyDenied {
            rule: "human-only".into(),
        };
        assert_eq!(key_store_error_key(&other), crate::error::error_key(&other));
    }

    #[test]
    fn the_key_never_shows() {
        let mut d = ready(Preset::Anthropic);
        d.set_key("sk-ant-very-secret".into());
        assert!(!format!("{d:?}").contains("sk-ant"));
        assert!(!d.key_display().contains('s'));
        let plan = d
            .save_plan(&AiSection::from_status(&status(&[])))
            .expect("saves");
        assert!(!format!("{plan:?}").contains("sk-ant"));
    }

    #[test]
    fn every_test_reason_has_a_string() {
        use norte_i18n::{Lang, t_in};
        let reasons = [
            AiTestReason::Auth,
            AiTestReason::Network,
            AiTestReason::Timeout,
            AiTestReason::NotFound,
            AiTestReason::Protocol,
            AiTestReason::RateLimited,
            AiTestReason::KeyUnreadable,
            AiTestReason::Other,
            AiTestReason::Unknown,
        ];
        let origins = [
            AiKeyOrigin::Missing,
            AiKeyOrigin::Unreadable,
            AiKeyOrigin::Env,
            AiKeyOrigin::Keyring,
            AiKeyOrigin::Age,
            AiKeyOrigin::Unknown,
        ];
        let keys = reasons
            .map(test_reason_key)
            .into_iter()
            .chain(origins.map(key_origin_key));
        for key in keys {
            for lang in [Lang::En, Lang::Es] {
                assert_ne!(t_in(lang, key), key, "{key} in {lang:?}");
            }
        }
    }

    #[test]
    fn a_role_cycles_through_the_names_then_none() {
        let mut s = status(&["a", "b"]);
        s.chat = Some("b".into());
        let section = AiSection::from_status(&s);
        assert_eq!(
            section.cycle_role(AiRole::Chat, 1),
            AiEffect::Write(vec![AiWrite::Unset {
                key: "chat_provider"
            }])
        );
        assert_eq!(
            section.cycle_role(AiRole::Chat, -1),
            AiEffect::Write(vec![AiWrite::set(&["ai"], "chat_provider", "a")])
        );
    }

    /// The key lives in a `TypedSecret`: zeroized on drop, with its buffer
    /// reserved so typing never reallocates — and the cap that comes with
    /// it is the visible proof.
    #[test]
    fn the_key_is_a_typed_secret() {
        let mut d = ProviderDialog::new(Preset::Anthropic);
        for _ in 0..300 {
            d.push_key_char('k');
        }
        let (_, key) = d.test_request();
        assert_eq!(key.map(|k| k.len()), Some(crate::secret::SECRET_MAX_CHARS));
        d.set_key("short".to_owned());
        assert_eq!(d.test_request().1.as_deref(), Some("short"));
    }

    #[test]
    fn a_test_lists_models_and_picking_one_sets_it() {
        let mut d = ProviderDialog::new(Preset::Ollama);
        // Every caller marks the test running before it asks.
        d.test = TestState::Running;
        d.apply_test(&AiProviderTestResult::Ok {
            models: vec![AiModel {
                id: "llama3".into(),
            }],
            reads_documents: false,
            reads_images: false,
            is_local: true,
        });
        d.pick_model(0);
        assert_eq!(d.model, "llama3");
        d.test = TestState::Running;
        d.apply_test(&AiProviderTestResult::Unknown);
        assert_eq!(d.test, TestState::Failed(AiTestReason::Unknown));
    }
}
