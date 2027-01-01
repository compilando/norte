//! Settings → AI in the terminal (ADR 0194): the screen `ctrl+a` opens over
//! settings, and its provider dialog.
//!
//! The model is the shared one (`norte_frontend::ai_settings`); this holds
//! the cursor and the dialog's focus, turns keys into what to launch
//! ([`Act`]), and runs it off the event loop — the key, the `[ai]` table,
//! the reload, in that order ([`run_job`]).

use std::path::PathBuf;
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyModifiers};
use futures::future::BoxFuture;
use norte_core::backend::Backend;
use norte_frontend::ai_settings::{
    AiEffect, AiRow, AiSection, AiWrite, Preset, ProviderDialog, TestState,
};
use norte_proto::Error;
use norte_proto::methods::{
    AiConsentInfo, AiConsentRevokeParams, AiKeyOrigin, AiProviderSpec, AiProviderTestResult,
    AiStatusResult, AiTestReason,
};

use crate::app::App;
use crate::jobs::InFlight;

/// What Settings → AI asks of the core. A trait so a test can record the
/// order without a keyring; [`Backend`] is the real one.
pub trait AiOps: Send + Sync {
    /// `ai.status`.
    fn status(&self) -> BoxFuture<'static, Result<AiStatusResult, Error>>;
    /// `ai.provider_test`; dropping the future withdraws it.
    fn test(
        &self,
        spec: AiProviderSpec,
        key: Option<String>,
    ) -> BoxFuture<'static, Result<AiProviderTestResult, Error>>;
    /// `ai.secret_set`.
    fn secret_set(
        &self,
        name: String,
        key: String,
    ) -> BoxFuture<'static, Result<AiKeyOrigin, Error>>;
    /// `ai.secret_forget`.
    fn secret_forget(&self, name: String) -> BoxFuture<'static, Result<bool, Error>>;
    /// `ai.reload`.
    fn reload(&self) -> BoxFuture<'static, Result<Vec<String>, Error>>;
    /// `ai.consents` (ADR 0200).
    fn consents(&self) -> BoxFuture<'static, Result<Vec<AiConsentInfo>, Error>>;
    /// `ai.consent_revoke`.
    fn consent_revoke(&self, p: AiConsentRevokeParams) -> BoxFuture<'static, Result<bool, Error>>;
}

impl AiOps for Backend {
    fn status(&self) -> BoxFuture<'static, Result<AiStatusResult, Error>> {
        let b = self.clone();
        Box::pin(async move { b.ai_status().await })
    }
    fn test(
        &self,
        spec: AiProviderSpec,
        key: Option<String>,
    ) -> BoxFuture<'static, Result<AiProviderTestResult, Error>> {
        let b = self.clone();
        Box::pin(async move { b.ai_provider_test(spec, key).await })
    }
    fn secret_set(
        &self,
        name: String,
        key: String,
    ) -> BoxFuture<'static, Result<AiKeyOrigin, Error>> {
        let b = self.clone();
        Box::pin(async move { b.ai_secret_set(&name, &key).await })
    }
    fn secret_forget(&self, name: String) -> BoxFuture<'static, Result<bool, Error>> {
        let b = self.clone();
        Box::pin(async move { b.ai_secret_forget(&name).await })
    }
    fn reload(&self) -> BoxFuture<'static, Result<Vec<String>, Error>> {
        let b = self.clone();
        Box::pin(async move { b.ai_reload().await })
    }
    fn consents(&self) -> BoxFuture<'static, Result<Vec<AiConsentInfo>, Error>> {
        let b = self.clone();
        Box::pin(async move { b.ai_consents().await })
    }
    fn consent_revoke(&self, p: AiConsentRevokeParams) -> BoxFuture<'static, Result<bool, Error>> {
        let b = self.clone();
        Box::pin(async move { b.ai_consent_revoke(&p).await })
    }
}

/// One change, in the order it must happen.
pub struct AiJob {
    secret: Option<(String, String)>,
    forget: Option<String>,
    writes: Vec<AiWrite>,
    done_key: &'static str,
    ask_enable: bool,
    from_dialog: bool,
}

/// How a change ended.
pub struct Applied {
    /// The reload's notices, or the Fluent key of the step that failed.
    pub result: Result<Vec<String>, &'static str>,
    /// `ai.status` afterwards, whatever happened.
    pub status: Option<AiStatusResult>,
    done_key: &'static str,
    ask_enable: bool,
    from_dialog: bool,
}

/// What lands back in the event loop.
pub enum AiOutcome {
    /// `ai.status` answered.
    Status(Result<AiStatusResult, Error>),
    /// A test answered.
    Tested(Result<AiProviderTestResult, Error>),
    /// A change landed.
    Applied(Box<Applied>),
    /// `ai.consents` answered.
    Consents(Result<Vec<AiConsentInfo>, Error>),
    /// A grant taken back (or not), and the grants listed again.
    Revoked {
        /// What `ai.consent_revoke` answered.
        removed: Result<bool, Error>,
        /// `ai.consents` afterwards.
        consents: Result<Vec<AiConsentInfo>, Error>,
    },
}

/// What a key asks the event loop to do.
pub enum Act {
    /// Nothing beyond what the screen already did.
    None,
    /// Leave the screen (back to settings).
    Close,
    /// Run a change.
    Run(Box<AiJob>),
    /// Test a provider.
    Test(AiProviderSpec, Option<String>),
    /// Withdraw what is in flight (the dialog closed).
    Abort,
    /// Take a standing grant back.
    Revoke(AiConsentRevokeParams),
}

/// The dialog's fields, in Tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The preset (new providers only).
    Preset,
    /// The name (new providers only).
    Name,
    /// The endpoint.
    BaseUrl,
    /// The model; ←/→ walk the tested list.
    Model,
    /// The key, typed blind.
    Key,
    /// Reads PDFs: kind decides → yes → no.
    Documents,
    /// Reads images, the same.
    Vision,
    /// The Test button.
    Test,
    /// The Save button.
    Save,
}

const FIELDS: [Field; 9] = [
    Field::Preset,
    Field::Name,
    Field::BaseUrl,
    Field::Model,
    Field::Key,
    Field::Documents,
    Field::Vision,
    Field::Test,
    Field::Save,
];

/// The open provider dialog.
pub struct AiDialogScreen {
    /// The shared model.
    pub dialog: ProviderDialog,
    /// Which field has the keyboard.
    pub field: Field,
    /// Why Save was refused, as a Fluent key.
    pub error: Option<&'static str>,
    /// The edited provider has a key stored.
    pub key_stored: bool,
    /// Remove was pressed once.
    pub confirm_remove: bool,
    /// A save is on its way.
    pub saving: bool,
}

impl AiDialogScreen {
    fn fields(&self) -> Vec<Field> {
        FIELDS
            .iter()
            .copied()
            .filter(|f| self.dialog.editing.is_none() || !matches!(f, Field::Preset | Field::Name))
            .collect()
    }

    fn step(&mut self, delta: isize) {
        let fields = self.fields();
        let at = fields.iter().position(|f| *f == self.field).unwrap_or(0);
        let n = fields.len().cast_signed();
        let next = (at.cast_signed() + delta).rem_euclid(n).cast_unsigned();
        self.field = fields[next];
    }
}

/// The screen.
pub struct AiScreen {
    /// What `ai.status` reported; `None` while asking.
    pub section: Option<AiSection>,
    /// The daemon does not serve AI settings.
    pub unavailable: bool,
    /// Which row the cursor is on.
    pub cursor: usize,
    /// The provider dialog, when open.
    pub dialog: Option<AiDialogScreen>,
    /// What the last save asks of the reader, as a Fluent key.
    pub notice: Option<&'static str>,
    /// The standing grants (ADR 0200), kept apart because they may land
    /// before the status does.
    consents: Vec<AiConsentInfo>,
}

impl AiScreen {
    /// A screen still asking `ai.status`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            section: None,
            unavailable: false,
            cursor: 0,
            dialog: None,
            notice: None,
            consents: Vec::new(),
        }
    }

    /// A screen over a status already known.
    #[must_use]
    pub fn loaded(status: &AiStatusResult) -> Self {
        let mut s = Self::new();
        s.section = Some(AiSection::from_status(status));
        s
    }

    /// A newer status, keeping the grants listed.
    fn set_status(&mut self, status: &AiStatusResult) {
        let mut section = AiSection::from_status(status);
        section.set_consents(self.consents.clone());
        self.section = Some(section);
        self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
    }

    /// `ai.consents` answered; a daemon without it lists none.
    pub fn land_consents(&mut self, res: Result<Vec<AiConsentInfo>, Error>) {
        self.consents = res.unwrap_or_default();
        if let Some(s) = self.section.as_mut() {
            s.set_consents(self.consents.clone());
        }
        self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
    }

    fn rows(&self) -> Vec<AiRow> {
        self.section
            .as_ref()
            .map(AiSection::rows)
            .unwrap_or_default()
    }

    /// A key. Pure: what needs the core comes back as an [`Act`].
    pub fn key(&mut self, mods: KeyModifiers, code: KeyCode) -> Act {
        if self.dialog.is_some() {
            return self.dialog_key(mods, code);
        }
        let n = self.rows().len();
        match code {
            KeyCode::Esc => Act::Close,
            KeyCode::Up => {
                self.cursor = self.cursor.saturating_sub(1);
                Act::None
            }
            KeyCode::Down => {
                self.cursor = (self.cursor + 1).min(n.saturating_sub(1));
                Act::None
            }
            KeyCode::Home => {
                self.cursor = 0;
                Act::None
            }
            KeyCode::End => {
                self.cursor = n.saturating_sub(1);
                Act::None
            }
            KeyCode::Left | KeyCode::Right => {
                let delta = if code == KeyCode::Left { -1 } else { 1 };
                match (self.rows().get(self.cursor), &self.section) {
                    (Some(AiRow::Role { role, .. }), Some(s)) => {
                        self.effect(s.cycle_role(*role, delta))
                    }
                    _ => Act::None,
                }
            }
            KeyCode::Enter => match &self.section {
                Some(s) => self.effect(s.activate(self.cursor)),
                None => Act::None,
            },
            _ => Act::None,
        }
    }

    fn effect(&mut self, effect: AiEffect) -> Act {
        match effect {
            AiEffect::None => Act::None,
            AiEffect::OpenDialog(dialog) => {
                let key_stored = dialog.editing.as_ref().is_some_and(|name| {
                    self.section.as_ref().is_some_and(|s| {
                        s.status().providers.iter().any(|p| {
                            p.name == *name
                                && !matches!(p.key, AiKeyOrigin::Missing | AiKeyOrigin::Unreadable)
                        })
                    })
                });
                let field = if dialog.editing.is_some() {
                    Field::BaseUrl
                } else {
                    Field::Preset
                };
                self.dialog = Some(AiDialogScreen {
                    dialog: *dialog,
                    field,
                    error: None,
                    key_stored,
                    confirm_remove: false,
                    saving: false,
                });
                Act::None
            }
            AiEffect::Write(writes) => {
                self.notice = None;
                Act::Run(Box::new(AiJob {
                    secret: None,
                    forget: None,
                    writes,
                    done_key: "ai-saved",
                    ask_enable: false,
                    from_dialog: false,
                }))
            }
            AiEffect::Remove { name, writes } => Act::Run(Box::new(AiJob {
                secret: None,
                forget: Some(name),
                writes,
                done_key: "ai-removed",
                ask_enable: false,
                from_dialog: false,
            })),
            AiEffect::Revoke(p) => Act::Revoke(p),
        }
    }

    fn dialog_key(&mut self, mods: KeyModifiers, code: KeyCode) -> Act {
        let plain = mods.is_empty() || mods == KeyModifiers::SHIFT;
        let section = self.section.as_ref();
        let Some(d) = self.dialog.as_mut() else {
            return Act::None;
        };
        // While saving the dialog stays: it is what says how the save ended.
        if d.saving {
            return Act::None;
        }
        if code == KeyCode::Esc {
            self.dialog = None;
            return Act::Abort;
        }
        if code == KeyCode::Char('d') && mods == KeyModifiers::CONTROL {
            return remove_step(d, section);
        }
        d.error = None;
        d.confirm_remove = false;
        match code {
            KeyCode::Tab | KeyCode::Down => d.step(1),
            KeyCode::BackTab | KeyCode::Up => d.step(-1),
            KeyCode::Left | KeyCode::Right => {
                let delta: isize = if code == KeyCode::Left { -1 } else { 1 };
                match d.field {
                    Field::Preset => {
                        let at = Preset::ALL
                            .iter()
                            .position(|p| *p == d.dialog.preset)
                            .unwrap_or(0);
                        let n = Preset::ALL.len().cast_signed();
                        let next = (at.cast_signed() + delta).rem_euclid(n).cast_unsigned();
                        d.dialog.set_preset(Preset::ALL[next]);
                    }
                    Field::Model => {
                        if let TestState::Passed { models, .. } = &d.dialog.test
                            && !models.is_empty()
                        {
                            let at = models.iter().position(|m| *m == d.dialog.model);
                            let n = models.len().cast_signed();
                            let next = at.map_or(0, |i| {
                                (i.cast_signed() + delta).rem_euclid(n).cast_unsigned()
                            });
                            d.dialog.pick_model(next);
                        }
                    }
                    Field::Documents => d.dialog.cycle_documents(),
                    Field::Vision => d.dialog.cycle_vision(),
                    _ => {}
                }
            }
            KeyCode::Char(c) if plain => match d.field {
                Field::Name => d.dialog.name.push(c),
                Field::BaseUrl => d.dialog.base_url.push(c),
                Field::Model => d.dialog.model.push(c),
                Field::Key => d.dialog.push_key_char(c),
                _ => {}
            },
            KeyCode::Backspace => match d.field {
                Field::Name => {
                    d.dialog.name.pop();
                }
                Field::BaseUrl => {
                    d.dialog.base_url.pop();
                }
                Field::Model => {
                    d.dialog.model.pop();
                }
                Field::Key => d.dialog.pop_key_char(),
                _ => {}
            },
            KeyCode::Enter => match d.field {
                Field::Documents => d.dialog.cycle_documents(),
                Field::Vision => d.dialog.cycle_vision(),
                Field::Test => {
                    d.dialog.test = TestState::Running;
                    let (spec, key) = d.dialog.test_request();
                    return Act::Test(spec, key);
                }
                Field::Save => return section.map_or(Act::None, |s| save_step(d, s)),
                _ => d.step(1),
            },
            _ => {}
        }
        Act::None
    }

    /// `ai.status` answered.
    pub fn land_status(&mut self, res: Result<AiStatusResult, Error>) {
        match res {
            Ok(s) => self.set_status(&s),
            Err(e) => {
                tracing::debug!(error = %e, "ai.status unavailable");
                self.unavailable = true;
            }
        }
    }

    /// A test answered; with the dialog since closed it is dropped.
    pub fn land_tested(&mut self, res: Result<AiProviderTestResult, Error>) {
        let Some(d) = self.dialog.as_mut() else {
            return;
        };
        match res {
            Ok(r) => d.dialog.apply_test(&r),
            Err(e) => {
                tracing::debug!(error = %e, "ai.provider_test failed");
                d.dialog.test = TestState::Failed(AiTestReason::Other);
            }
        }
    }

    /// A change landed; what the bar says.
    pub fn land_applied(&mut self, a: &Applied) -> String {
        if let Some(s) = &a.status {
            self.set_status(s);
        }
        match &a.result {
            Ok(_) => {
                if a.from_dialog {
                    self.dialog = None;
                }
                if a.ask_enable {
                    self.notice = Some("ai-dialog-ask-enable");
                }
            }
            Err(key) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.saving = false;
                    d.error = Some(key);
                }
            }
        }
        applied_message(a)
    }

    /// Pasted text goes to the dialog's focused text field (an API key is
    /// usually pasted); with no dialog it is dropped.
    pub fn paste(&mut self, text: &str) {
        let Some(d) = self.dialog.as_mut() else {
            return;
        };
        if d.saving {
            return;
        }
        for c in text.chars().filter(|c| !c.is_control()) {
            match d.field {
                Field::Name => d.dialog.name.push(c),
                Field::BaseUrl => d.dialog.base_url.push(c),
                Field::Model => d.dialog.model.push(c),
                Field::Key => d.dialog.push_key_char(c),
                _ => return,
            }
        }
    }

    /// The rows, for painting.
    #[must_use]
    pub fn painted_rows(&self) -> Vec<AiRow> {
        self.rows()
    }
}

impl Default for AiScreen {
    fn default() -> Self {
        Self::new()
    }
}

fn save_step(d: &mut AiDialogScreen, section: &AiSection) -> Act {
    match d.dialog.save_plan(section) {
        Err(e) => {
            d.error = Some(e.key());
            Act::None
        }
        Ok(plan) => {
            d.saving = true;
            let name = d.dialog.test_request().0.name;
            Act::Run(Box::new(AiJob {
                secret: plan.secret.map(|k| (name, k)),
                forget: None,
                writes: plan.writes,
                done_key: "ai-saved",
                ask_enable: plan.ask_enable,
                from_dialog: true,
            }))
        }
    }
}

/// `ctrl+d`: the first press asks, the second forgets the key and the table.
fn remove_step(d: &mut AiDialogScreen, section: Option<&AiSection>) -> Act {
    let Some(name) = d.dialog.editing.clone() else {
        return Act::None;
    };
    if !d.confirm_remove {
        d.confirm_remove = true;
        return Act::None;
    }
    let effect = section.and_then(|s| {
        let row = s
            .rows()
            .iter()
            .position(|r| matches!(r, AiRow::Provider(p) if p.name == name))?;
        Some(s.remove(row))
    });
    match effect {
        Some(AiEffect::Remove { name, writes }) => {
            d.saving = true;
            Act::Run(Box::new(AiJob {
                secret: None,
                forget: Some(name),
                writes,
                done_key: "ai-removed",
                ask_enable: false,
                from_dialog: true,
            }))
        }
        _ => Act::None,
    }
}

/// Runs a change: the key, then the writes (blocking, off the runtime's
/// threads), then the reload; then `ai.status`, whatever happened.
pub async fn run_job(ops: Arc<dyn AiOps>, job: AiJob, dir: PathBuf) -> Applied {
    let AiJob {
        secret,
        forget,
        writes,
        done_key,
        ask_enable,
        from_dialog,
    } = job;
    let result = async {
        let err = |e: Error| norte_frontend::error::error_key(&e);
        if let Some((name, key)) = secret {
            ops.secret_set(name, key)
                .await
                .map_err(|e| norte_frontend::ai_settings::key_store_error_key(&e))?;
        }
        if let Some(name) = forget {
            ops.secret_forget(name).await.map_err(err)?;
        }
        tokio::task::spawn_blocking(move || writes.iter().try_for_each(|w| w.apply(&dir)))
            .await
            .map_err(|_| err(Error::Internal { panic: true }))?
            .map_err(|e| norte_frontend::error::io_error_key(&e))?;
        ops.reload().await.map_err(err)
    }
    .await;
    let status = ops.status().await.ok();
    Applied {
        result,
        status,
        done_key,
        ask_enable,
        from_dialog,
    }
}

/// Saves a provider the welcome set up (ADR 0209): `ai.status` for the
/// section the plan is checked against, then [`run_job`] — the same key,
/// writes and reload as Settings → AI. Setting a provider up there means
/// using it, so a first one also turns the assistant on.
pub async fn save_dialog(ops: Arc<dyn AiOps>, dialog: ProviderDialog, dir: PathBuf) -> Applied {
    let failed = |key| Applied {
        result: Err(key),
        status: None,
        done_key: "ai-saved",
        ask_enable: false,
        from_dialog: false,
    };
    let section = match ops.status().await {
        Ok(s) => AiSection::from_status(&s),
        Err(e) => return failed(norte_frontend::error::error_key(&e)),
    };
    let plan = match dialog.save_plan(&section) {
        Ok(p) => p,
        Err(e) => return failed(e.key()),
    };
    let mut writes = plan.writes;
    if plan.ask_enable {
        writes.push(AiWrite::Set {
            table: vec!["ai".to_owned()],
            key: "enabled",
            value: true.into(),
        });
    }
    let name = dialog.test_request().0.name;
    let job = AiJob {
        secret: plan.secret.map(|k| (name, k)),
        forget: None,
        writes,
        done_key: "ai-saved",
        ask_enable: false,
        from_dialog: false,
    };
    run_job(ops, job, dir).await
}

/// `ctrl+a` from settings: opens the screen and asks `ai.status`.
pub fn open(app: &mut App, ops: &Arc<dyn AiOps>, work: &mut InFlight) {
    app.ai_screen = Some(AiScreen::new());
    let status = Arc::clone(ops);
    work.ai_settings
        .spawn(async move { AiOutcome::Status(status.status().await) });
    let consents = Arc::clone(ops);
    work.ai_settings
        .spawn(async move { AiOutcome::Consents(consents.consents().await) });
}

/// Withdraws the provider test in flight, if any.
fn abort_test(work: &mut InFlight) {
    if let Some(h) = work.ai_test.take() {
        h.abort();
    }
}

/// A key with the screen open.
pub fn on_key(
    app: &mut App,
    ops: &Arc<dyn AiOps>,
    work: &mut InFlight,
    mods: KeyModifiers,
    code: KeyCode,
) {
    if mods.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
        app.quit = true;
        return;
    }
    let Some(screen) = app.ai_screen.as_mut() else {
        return;
    };
    app.needs_frame = true;
    match screen.key(mods, code) {
        Act::None => {}
        Act::Close => {
            app.ai_screen = None;
            abort_test(work);
        }
        Act::Abort => abort_test(work),
        Act::Revoke(p) => {
            let ops = Arc::clone(ops);
            work.ai_settings.spawn(async move {
                let removed = ops.consent_revoke(p).await;
                AiOutcome::Revoked {
                    removed,
                    consents: ops.consents().await,
                }
            });
        }
        Act::Test(spec, key) => {
            abort_test(work);
            let ops = Arc::clone(ops);
            work.ai_test = Some(
                work.ai_settings
                    .spawn(async move { AiOutcome::Tested(ops.test(spec, key).await) }),
            );
        }
        Act::Run(job) => {
            // The user layer, never the active profile: the daemon reads
            // `[ai]` without one (ADR 0194).
            let Some(dir) = norte_config::user_config_dir() else {
                if let Some(d) = app.ai_screen.as_mut().and_then(|s| s.dialog.as_mut()) {
                    d.saving = false;
                }
                app.message = Some(norte_i18n::t("msg-settings-no-config-dir"));
                return;
            };
            let ops = Arc::clone(ops);
            work.ai_settings
                .spawn(async move { AiOutcome::Applied(Box::new(run_job(ops, *job, dir).await)) });
        }
    }
}

/// What came back. A change says how it ended even with the screen since
/// closed; a status or a test with no screen has nowhere to land.
pub fn harvest(app: &mut App, res: Result<AiOutcome, tokio::task::JoinError>) {
    app.needs_frame = true;
    match res {
        Ok(AiOutcome::Applied(a)) => {
            app.message = Some(match app.ai_screen.as_mut() {
                Some(screen) => screen.land_applied(&a),
                None => applied_message(&a),
            });
        }
        Ok(AiOutcome::Status(r)) => {
            if let Some(screen) = app.ai_screen.as_mut() {
                screen.land_status(r);
            }
        }
        Ok(AiOutcome::Tested(r)) => {
            if let Some(screen) = app.ai_screen.as_mut() {
                screen.land_tested(r);
            } else if let Some(w) = app.wizard.as_mut() {
                // The welcome's Assistant step: a failed call reads as a
                // failed test, which is what the reader can act on.
                w.apply_test(&r.unwrap_or(AiProviderTestResult::Unknown));
            }
        }
        Ok(AiOutcome::Consents(r)) => {
            if let Some(screen) = app.ai_screen.as_mut() {
                screen.land_consents(r);
            }
        }
        // Said even with the screen since closed: it is a change.
        Ok(AiOutcome::Revoked { removed, consents }) => {
            app.message = Some(match removed {
                Ok(_) => norte_i18n::t("ai-consent-revoked"),
                Err(e) => norte_i18n::ta(
                    "ai-consent-revoke-failed",
                    &[("why", &norte_i18n::t(norte_frontend::error::error_key(&e)))],
                ),
            });
            if let Some(screen) = app.ai_screen.as_mut() {
                screen.land_consents(consents);
            }
        }
        // Aborted on purpose (a test), or died.
        Err(e) => {
            if !e.is_cancelled() {
                app.message = Some(norte_i18n::t("err-internal"));
            }
        }
    }
}

/// What the bar says of a change.
fn applied_message(a: &Applied) -> String {
    match &a.result {
        Ok(notices) => match notices.first() {
            Some(n) => norte_i18n::ta("ai-reload-notice", &[("notice", n)]),
            None => norte_i18n::t(a.done_key),
        },
        Err(key) => norte_i18n::t(key),
    }
}
