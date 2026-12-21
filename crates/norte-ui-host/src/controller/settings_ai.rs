//! Settings → AI (ADR 0194): reading `ai.status`, the provider dialog, and
//! applying a change — key, config, reload — off the actor (rule 2).
//!
//! Part of `controller`: `State` methods, like the other modules here.

#[allow(clippy::wildcard_imports)]
use super::*;

use norte_frontend::ai_settings::{AiEffect, AiRow, AiSection, AiWrite, TestState};
use norte_proto::methods::AiTestReason;

use crate::action::{AiDialogForm, AiDialogOp};
use crate::settings_ai::{AiDialogState, preset_of};

/// How an AI change ended, back on the actor.
pub(super) struct AiApplied {
    /// The reload's notices, or the Fluent key of the step that failed.
    pub(super) result: Result<Vec<String>, &'static str>,
    /// `ai.status` after it, whatever happened: the screen says what IS.
    pub(super) status: Option<norte_proto::methods::AiStatusResult>,
    /// What the bar says when it went well.
    pub(super) done_key: &'static str,
    /// The first provider landed with AI off: ask to turn it on.
    pub(super) ask_enable: bool,
    /// It came from the dialog, which closes on success.
    pub(super) from_dialog: bool,
}

/// One AI change, in the order it must happen: the key first, so a config
/// never names a provider whose key could not be stored; the reload last.
struct AiJob {
    secret: Option<(String, String)>,
    forget: Option<String>,
    writes: Vec<AiWrite>,
    done_key: &'static str,
    ask_enable: bool,
    from_dialog: bool,
}

/// What a dialog step leaves to do once its borrow is released.
enum Next {
    Paint,
    Nothing,
    Test(u64, norte_proto::methods::AiProviderSpec, Option<String>),
    Run(AiJob),
}

impl State {
    /// Settings' projection as a patch.
    fn settings_patch(&mut self) -> BridgeEnvelope<UiUpdate> {
        let change = ViewChange::Settings {
            settings: self.vista_settings(),
        };
        self.parche(vec![change])
    }

    /// Asks `ai.status` for the section; the answer lands in
    /// [`Self::ai_status_arrived`].
    pub(super) fn ask_ai_status(backend: &Arc<dyn HostBackend>, mailbox: &mpsc::Sender<Message>) {
        let backend = Arc::clone(backend);
        let mailbox = mailbox.clone();
        tokio::spawn(async move {
            let res = backend.ai_status().await;
            let _ = mailbox
                .send(Message::Background(Box::new(Background::AiStatus(
                    Box::new(res),
                ))))
                .await;
            // After the status, so the section is there to hold them.
            let consents = backend.ai_consents().await;
            let _ = mailbox
                .send(Message::Background(Box::new(Background::AiConsents {
                    consents,
                    revoked: None,
                })))
                .await;
        });
    }

    /// The grants listed (ADR 0200), and what a revoke before them said. A
    /// daemon that does not list them lists none.
    pub(super) fn ai_consents_arrived(
        &mut self,
        consents: Result<Vec<norte_proto::methods::AiConsentInfo>, Error>,
        revoked: Option<Result<bool, Error>>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        let mut out = Vec::new();
        if let Some(section) = self.settings.as_mut().and_then(|s| s.ai.as_mut()) {
            section.set_consents(consents.unwrap_or_default());
            out.push(self.settings_patch());
        }
        match revoked {
            Some(Ok(_)) => out.extend(self.say("ai-consent-revoked")),
            Some(Err(e)) => {
                let why = norte_i18n::t_in(self.lang, norte_frontend::error::error_key(&e));
                out.extend(self.say_with("ai-consent-revoke-failed", &[("why", &why)]));
            }
            None => {}
        }
        out
    }

    /// Takes a grant back off the actor, then lists them again.
    fn ai_revoke(
        &self,
        p: norte_proto::methods::AiConsentRevokeParams,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let (backend, mailbox) = (Arc::clone(backend), mailbox.clone());
        tokio::spawn(async move {
            let revoked = backend.ai_consent_revoke(p).await;
            let consents = backend.ai_consents().await;
            let _ = mailbox
                .send(Message::Background(Box::new(Background::AiConsents {
                    consents,
                    revoked: Some(revoked),
                })))
                .await;
        });
        (self.applied(), Vec::new())
    }

    /// The section appears. A daemon that does not serve `ai.status` leaves
    /// settings as they were: no section is better than an empty one.
    pub(super) fn ai_status_arrived(
        &mut self,
        res: Result<norte_proto::methods::AiStatusResult, Error>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        let Some(settings) = self.settings.as_mut() else {
            return Vec::new();
        };
        match res {
            Ok(status) => match settings.ai.as_mut() {
                // The grants listed stay.
                Some(section) => section.set_status(&status),
                None => settings.ai = Some(AiSection::from_status(&status)),
            },
            Err(e) => {
                tracing::debug!(error = %e, "ai.status unavailable");
                return Vec::new();
            }
        }
        vec![self.settings_patch()]
    }

    /// Enter on an AI row.
    pub(super) fn ai_effect(
        &mut self,
        effect: AiEffect,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(settings) = self.settings.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        let job = match effect {
            AiEffect::None => return (self.applied(), Vec::new()),
            AiEffect::Revoke(p) => return self.ai_revoke(p, backend, mailbox),
            AiEffect::OpenDialog(dialog) => {
                let Some(section) = settings.ai.as_ref() else {
                    return (Self::stale(StaleAction::Modal), Vec::new());
                };
                settings.ai_dialog = Some(AiDialogState::new(*dialog, section));
                return (self.applied(), vec![self.settings_patch()]);
            }
            AiEffect::Write(writes) => {
                // Whatever was asked after the last save is answered by
                // touching the section.
                settings.ai_notice = None;
                AiJob {
                    secret: None,
                    forget: None,
                    writes,
                    done_key: "ai-saved",
                    ask_enable: false,
                    from_dialog: false,
                }
            }
            AiEffect::Remove { name, writes } => AiJob {
                secret: None,
                forget: Some(name),
                writes,
                done_key: "ai-removed",
                ask_enable: false,
                from_dialog: false,
            },
        };
        self.ai_run(job, backend, mailbox)
    }

    /// Runs an AI change off the actor.
    fn ai_run(
        &mut self,
        job: AiJob,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        // Never the profile: the daemon reads `[ai]` without one.
        let Some(dir) = self.user_write_dir() else {
            if let Some(d) = self.settings.as_mut().and_then(|s| s.ai_dialog.as_mut()) {
                d.saving = false;
            }
            return (
                ActionAck::Unavailable {
                    reason_key: "host-no-config-dir".to_owned(),
                },
                self.say("host-no-config-dir"),
            );
        };
        let backend = Arc::clone(backend);
        let mailbox = mailbox.clone();
        let AiJob {
            secret,
            forget,
            writes,
            done_key,
            ask_enable,
            from_dialog,
        } = job;
        tokio::spawn(async move {
            let result = async {
                let err = |e: Error| norte_frontend::error::error_key(&e);
                if let Some((name, key)) = secret {
                    backend
                        .ai_secret_set(name, key)
                        .await
                        .map_err(|e| norte_frontend::ai_settings::key_store_error_key(&e))?;
                }
                if let Some(name) = forget {
                    backend.ai_secret_forget(name).await.map_err(err)?;
                }
                tokio::task::spawn_blocking(move || writes.iter().try_for_each(|w| w.apply(&dir)))
                    .await
                    .map_err(|_| err(Error::Internal { panic: true }))?
                    .map_err(|e| io_key(&e))?;
                backend.ai_reload().await.map_err(err)
            }
            .await;
            let status = backend.ai_status().await.ok();
            let done = AiApplied {
                result,
                status,
                done_key,
                ask_enable,
                from_dialog,
            };
            let _ = mailbox
                .send(Message::Background(Box::new(Background::AiApplied(
                    Box::new(done),
                ))))
                .await;
        });
        (self.applied(), vec![self.settings_patch()])
    }

    /// An AI change landed: the section shows what `ai.status` says now.
    pub(super) fn ai_applied(&mut self, done: &AiApplied) -> Vec<BridgeEnvelope<UiUpdate>> {
        let mut out = Vec::new();
        if let Some(settings) = self.settings.as_mut() {
            if let Some(status) = &done.status {
                match settings.ai.as_mut() {
                    Some(section) => section.set_status(status),
                    None => settings.ai = Some(AiSection::from_status(status)),
                }
            }
            match done.result {
                Ok(_) => {
                    if done.from_dialog {
                        settings.ai_dialog = None;
                    }
                    if done.ask_enable {
                        settings.ai_notice = Some("ai-dialog-ask-enable");
                    }
                }
                Err(key) => {
                    if let Some(d) = settings.ai_dialog.as_mut() {
                        d.saving = false;
                        d.confirm_remove = false;
                        d.error = Some(key);
                    }
                }
            }
            out.push(self.settings_patch());
        }
        match &done.result {
            Ok(notices) => match notices.first() {
                Some(n) => out.extend(self.say_with("ai-reload-notice", &[("notice", n)])),
                None => out.extend(self.say(done.done_key)),
            },
            Err(key) => out.extend(self.say(key)),
        }
        out
    }

    /// A step in the provider dialog.
    pub(super) fn ai_dialog_action(
        &mut self,
        op: &AiDialogOp,
        form: AiDialogForm,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(settings) = self.settings.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        if matches!(op, AiDialogOp::Cancel) {
            // Dropping the state aborts the test on its way.
            settings.ai_dialog = None;
            return (self.applied(), vec![self.settings_patch()]);
        }
        let Some(state) = settings.ai_dialog.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        if state.saving {
            return (self.applied(), Vec::new());
        }
        state.take_form(form);
        state.error = None;
        if !matches!(op, AiDialogOp::Remove) {
            state.confirm_remove = false;
        }
        let next = dialog_step(state, settings.ai.as_ref(), op);
        match next {
            Next::Nothing => (self.applied(), Vec::new()),
            Next::Paint => (self.applied(), vec![self.settings_patch()]),
            Next::Run(job) => self.ai_run(job, backend, mailbox),
            Next::Test(seq, spec, key) => {
                let backend = Arc::clone(backend);
                let mailbox = mailbox.clone();
                let task = tokio::spawn(async move {
                    let res = backend.ai_provider_test(spec, key).await;
                    let _ = mailbox
                        .send(Message::Background(Box::new(Background::AiTested(
                            seq, res,
                        ))))
                        .await;
                });
                if let Some(state) = self.settings.as_mut().and_then(|s| s.ai_dialog.as_mut()) {
                    state.test_task = Some(task.abort_handle());
                } else {
                    task.abort();
                }
                (self.applied(), vec![self.settings_patch()])
            }
        }
    }

    /// A provider test answered. One for a test since replaced, or for a
    /// dialog since closed, is dropped.
    pub(super) fn ai_tested(
        &mut self,
        seq: u64,
        res: Result<norte_proto::methods::AiProviderTestResult, Error>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        let Some(state) = self.settings.as_mut().and_then(|s| s.ai_dialog.as_mut()) else {
            return Vec::new();
        };
        if state.test_seq != seq {
            return Vec::new();
        }
        state.test_task = None;
        match res {
            Ok(r) => state.dialog.apply_test(&r),
            Err(e) => {
                tracing::debug!(error = %e, "ai.provider_test failed");
                state.dialog.test = TestState::Failed(AiTestReason::Other);
            }
        }
        vec![self.settings_patch()]
    }
}

/// What a dialog step does to the dialog, and what is left to launch.
fn dialog_step(state: &mut AiDialogState, section: Option<&AiSection>, op: &AiDialogOp) -> Next {
    match op {
        AiDialogOp::Cancel => Next::Nothing,
        AiDialogOp::Preset { preset } => {
            if let Some(p) = preset_of(preset) {
                state.dialog.set_preset(p);
            }
            Next::Paint
        }
        AiDialogOp::Documents => {
            state.dialog.cycle_documents();
            Next::Paint
        }
        AiDialogOp::Vision => {
            state.dialog.cycle_vision();
            Next::Paint
        }
        AiDialogOp::PickModel { index } => {
            state.dialog.pick_model(*index as usize);
            Next::Paint
        }
        AiDialogOp::Test => {
            state.test_seq += 1;
            state.dialog.test = TestState::Running;
            if let Some(t) = state.test_task.take() {
                t.abort();
            }
            let (spec, key) = state.dialog.test_request();
            Next::Test(state.test_seq, spec, key)
        }
        AiDialogOp::Save => section.map_or(Next::Nothing, |s| save_step(state, s)),
        AiDialogOp::Remove => remove_step(state, section),
    }
}

/// Save: refused with its reason, or the job — key, table, reload.
fn save_step(state: &mut AiDialogState, section: &AiSection) -> Next {
    match state.dialog.save_plan(section) {
        Err(e) => {
            state.error = Some(e.key());
            Next::Paint
        }
        Ok(plan) => {
            state.saving = true;
            let name = state.dialog.test_request().0.name;
            Next::Run(AiJob {
                secret: plan.secret.map(|k| (name, k)),
                forget: None,
                writes: plan.writes,
                done_key: "ai-saved",
                ask_enable: plan.ask_enable,
                from_dialog: true,
            })
        }
    }
}

/// Remove: the first press asks, the second forgets the key and the table.
fn remove_step(state: &mut AiDialogState, section: Option<&AiSection>) -> Next {
    let Some(name) = state.dialog.editing.clone() else {
        return Next::Nothing;
    };
    if !state.confirm_remove {
        state.confirm_remove = true;
        return Next::Paint;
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
            state.saving = true;
            Next::Run(AiJob {
                secret: None,
                forget: Some(name),
                writes,
                done_key: "ai-removed",
                ask_enable: false,
                from_dialog: true,
            })
        }
        _ => Next::Nothing,
    }
}
