//! The first-run wizard in the window (spec 2026-09-10): opening, moving,
//! confirming, and writing what was chosen through the SAME path as the
//! settings screen (`write_setting`). The model is shared with the
//! terminal; what lives here is the live theme preview and the writing.

// The same `impl State` split into pieces: the parent's imports, like the
// other `controller` modules (ADR 0086).
#[allow(clippy::wildcard_imports)]
use super::*;
use norte_frontend::wizard::{Button, Outcome, Wizard, WizardInit};

/// The miniature's grid: the renderer scales it to the room it has.
const PREVIEW_W: u16 = 120;
const PREVIEW_H: u16 = 36;

impl State {
    /// Opens the wizard with the presets and themes there are, starting on
    /// whatever is current. The renderer sends this when the catalogue says
    /// `first_run`.
    pub(super) fn open_wizard(&mut self) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        // Once per host session: a webview reload — the one a language
        // chosen here causes, too (ADR 0188) — sends this again, and must
        // neither restart the wizard nor reopen one already answered.
        if self.wizard_seen {
            return (self.applied(), vec![self.parche_wizard()]);
        }
        self.open_wizard_again()
    }

    /// `app.setup` (ADR 0209): the welcome on what is in use now. Also
    /// what the first run ends up in.
    pub(super) fn open_wizard_again(&mut self) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        self.wizard_seen = true;
        self.wizard = Some(Box::new(Wizard::new(self.wizard_init())));
        let mut outgoing = self.close_splash();
        outgoing.push(self.parche_wizard());
        (self.applied(), outgoing)
    }

    /// What the welcome opens with, like the terminal's `wizard::init`.
    fn wizard_init(&self) -> WizardInit {
        WizardInit {
            presets: norte_frontend::keymap::presets::NAMES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            themes: norte_frontend::theme::theme_names(&self.config.user_themes),
            // No language step when the run pinned one (see the terminal's).
            languages: if norte_i18n::pinned_lang().is_some() {
                Vec::new()
            } else {
                norte_i18n::Lang::all()
            },
            current_lang: Some(self.lang),
            current_preset: self.config.common.preset.clone(),
            current_theme: self
                .config
                .common
                .ui_theme
                .clone()
                .unwrap_or_else(|| "default".to_owned()),
            current_layout: self.config.common.ui_layout.clone(),
            // Against the FACTORY tree (see the terminal's): a mismatch only
            // costs an extra "keep" row.
            layout_customised: norte_frontend::layout::presets::tree(
                self.config
                    .common
                    .ui_layout
                    .as_deref()
                    .unwrap_or("orthodox"),
            )
            .map_or(true, |factory| factory != self.tree),
            icons: true,
        }
    }

    /// `app.setup-reset`: the question. Only `approve` resets; Enter
    /// answers `cancel` (`controller/input.rs`).
    pub(super) fn ask_setup_reset(&mut self) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let id = ModalId(self.next_modal);
        self.next_modal += 1;
        let vista = DialogView {
            id,
            title_key: "setup-reset-title".to_owned(),
            destination: None,
            subject: None,
            asker: None,
            deadline: None,
            deadline_at_ms: None,
            body: vec![crate::dto::DialogLine {
                text: clamp_display(norte_i18n::t_in(self.lang, "setup-reset-ask")),
                hostile: false,
            }],
            overflow_note: String::new(),
            overflow_hostile: false,
            choices: vec![
                DialogChoice {
                    id: "approve".to_owned(),
                    label_key: "setup-reset-button".to_owned(),
                    destructive: true,
                },
                DialogChoice {
                    id: "cancel".to_owned(),
                    label_key: "dialog-cancel".to_owned(),
                    destructive: false,
                },
            ],
            input: None,
            input_hostile: false,
            input_secret: false,
            fields: Vec::new(),
            dest_check: crate::dto::DestCheckView::NotAsked,
        };
        self.dialogs.push(Dialog {
            id,
            vista,
            typed: Typed::Text(String::new()),
            recognized: true,
            on_confirm: Some(Pending::SetupReset),
        });
        let change = ViewChange::Dialogs {
            dialogs: self.dialog_views(),
        };
        (self.applied(), vec![self.parche(vec![change])])
    }

    /// The reset, approved: off the actor, then [`Self::setup_reset_done`].
    pub(super) fn reset_setup(
        &mut self,
        dir: std::path::PathBuf,
        stamp: String,
        mailbox: &mpsc::Sender<Message>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        let layers = self.layers_actuales();
        let mailbox = mailbox.clone();
        tokio::task::spawn_blocking(move || {
            let res = norte_config::reset_keeping_favorites(&dir, &stamp)
                .map(|backup| (backup, norte_frontend::config::load(&layers).ok()))
                // The Fluent key, never the OS's translated text (#73).
                .map_err(|e| io_key(&e).to_owned());
            let _ = mailbox.blocking_send(Message::Background(Box::new(Background::SetupReset(
                Box::new(res),
            ))));
        });
        Vec::new()
    }

    /// The reset landed: the configuration is reread, it is said where the
    /// old file went, and the welcome opens on the defaults.
    pub(super) fn setup_reset_done(
        &mut self,
        res: SetupResetResult,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        let (backup, cfg) = match res {
            Ok(done) => done,
            Err(key) => {
                let error = norte_i18n::t_in(self.lang, &key);
                return self.say_with("setup-reset-failed", &[("error", &error)]);
            }
        };
        let mut outgoing = Vec::new();
        if let Some(cfg) = cfg {
            let _ = self.apply_config(cfg, backend, mailbox);
            // `apply_config` leaves the snapshot to its caller: the key
            // bar, the menus and the columns change with the file.
            let snap = self.snapshot();
            outgoing.push(self.over(UiUpdate::Snapshot(Box::new(snap))));
        }
        outgoing.extend(match backup {
            Some(p) => {
                // Lossy for display only (rule 1), masked like any path.
                let shown = norte_encoding::mask_terminal_hazards(&p.to_string_lossy());
                self.say_with("setup-reset-done", &[("backup", &shown)])
            }
            None => self.say("setup-reset-none"),
        });
        outgoing.extend(self.open_wizard_again().1);
        outgoing
    }

    /// Sets up the splash screen (spec 2026-09-15, ADR 0115).
    ///
    /// Through the SAME gate as the terminal: `off` sets nothing, the wizard
    /// wins — of two things that would cover the first frame, the one that
    /// asks something goes first — and `brief` removes itself once its
    /// deadline passes.
    pub(super) fn open_splash(&mut self) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        use norte_config::load::SplashMode;
        let mode = self.config.common.ui_chrome.splash();
        // It is shown ONCE per host session, and only if nothing is already
        // asking for something. The renderer sends `splash_open` on every one
        // of its own startups — and the host survives a webview reload — so
        // without the flag, a mid-session reload would cover up what you were
        // looking at. And of two things that cover the screen, the one that
        // ASKS goes first: a dialog or the viewer stay in front, and this way
        // no digit ends up navigating the panel behind it while a question
        // with a deadline is waiting for an answer.
        if mode == SplashMode::Off
            || self.splash_seen
            || self.wizard.is_some()
            || !self.dialogs.is_empty()
            || self.visor.is_some()
        {
            return (self.applied(), Vec::new());
        }
        self.splash_seen = true;
        let sections = if mode == SplashMode::Home {
            self.splash_sources()
        } else {
            // `brief` goes WITHOUT sections: it removes itself, so a list of
            // places there would be an offer withdrawn before it can be
            // accepted.
            Vec::new()
        };
        self.splash = Some(norte_frontend::splash::SplashView {
            art: norte_frontend::splash::ART,
            version: norte_frontend::version::VERSION.to_owned(),
            revision: norte_frontend::version::VERSION_LINE
                .split_once(' ')
                .map_or_else(String::new, |(_, rest)| rest.to_owned()),
            daemon: norte_frontend::splash::Daemon::Connected,
            sections,
        });
        // The deadline comes from `[ui] splash_ms`, not a constant: a splash
        // screen that does not give time to read it is just in the way, and
        // how much "time" is depends on who is looking.
        self.splash_until_ms = (mode == SplashMode::Brief)
            .then(|| super::now_ms() + i64::from(self.config.common.ui_chrome.splash_ms()));
        (self.applied(), vec![self.parche_splash()])
    }

    /// THIS window's sections: where you usually go, and what you saved.
    fn splash_sources(&self) -> Vec<norte_frontend::splash::SplashSection> {
        use norte_frontend::splash::{SplashRow, SplashSection};
        let popular: Vec<SplashRow> = self
            .popular
            .ranked()
            .into_iter()
            .take(5)
            .map(|e| {
                let (text, _) = norte_frontend::display::path_display(&e.path);
                SplashRow {
                    label: clamp_display(text),
                    detail: e.visits.to_string(),
                    command: "nav.enter".to_owned(),
                    arg: Some(e.path.to_wire()),
                }
            })
            .collect();
        let favorites: Vec<SplashRow> = self
            .config
            .common
            .hotlist
            .iter()
            .take(5)
            .filter_map(|h| {
                let target = h.target.as_ref().ok()?;
                let (name, _) = norte_frontend::display_name(h.name.as_bytes());
                let (path, _) = norte_frontend::display::path_display(target);
                Some(SplashRow {
                    label: clamp_display(name),
                    detail: clamp_display(path),
                    command: "nav.enter".to_owned(),
                    arg: Some(target.to_wire()),
                })
            })
            .collect();
        [("splash-popular", popular), ("splash-bookmarks", favorites)]
            .into_iter()
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(title_key, rows)| SplashSection { title_key, rows })
            .collect()
    }

    /// The splash screen, for the snapshot and for the patch.
    pub(super) fn vista_splash(&self) -> Option<crate::dto::SplashView> {
        let s = self.splash.as_ref()?;
        let numbered = norte_frontend::splash::numbered(&s.sections);
        let mut n = 0u8;
        Some(crate::dto::SplashView {
            art: s.art.iter().map(|l| (*l).to_owned()).collect(),
            version: clamp_display(s.version.clone()),
            revision: clamp_display(s.revision.clone()),
            daemon: clamp_display(norte_i18n::t_in(self.lang, s.daemon.key())),
            hint: clamp_display(norte_i18n::t_in(
                self.lang,
                if numbered.is_empty() {
                    "splash-hint"
                } else {
                    "splash-hint-home"
                },
            )),
            sections: s
                .sections
                .iter()
                .map(|sec| crate::dto::SplashSectionView {
                    title: clamp_display(norte_i18n::t_in(self.lang, sec.title_key)),
                    rows: sec
                        .rows
                        .iter()
                        .map(|f| {
                            n = n.saturating_add(1);
                            crate::dto::SplashRowView {
                                // Zero = the row is read but has no key that
                                // calls it: beyond nine, nothing is promised.
                                number: u8::from(usize::from(n) <= numbered.len()) * n,
                                label: clamp_display(f.label.clone()),
                                detail: clamp_display(f.detail.clone()),
                            }
                        })
                        .collect(),
                })
                .collect(),
            // What is LEFT, not when it expires: the renderer does not share
            // a clock with the host — not even a process — so an absolute
            // timestamp would be a number that means nothing there.
            close_after_ms: self
                .splash_until_ms
                .map(|until| u32::try_from((until - super::now_ms()).max(0)).unwrap_or(u32::MAX)),
        })
    }

    fn parche_splash(&mut self) -> BridgeEnvelope<UiUpdate> {
        let change = ViewChange::Splash {
            splash: self.vista_splash(),
        };
        self.parche(vec![change])
    }

    /// Opens whatever a NUMBERED row of the splash screen says, and removes
    /// it.
    ///
    /// The number is the PAINTED one (1..=9), not an index, because that is
    /// what the reader types or presses. A number no row carries is not an
    /// error: it just removes the screen, same as any other key — demanding
    /// aim to leave a welcome screen would be an odd punishment.
    ///
    /// It navigates with [`Trail::Record`] on purpose: entering from here is
    /// a visit like any other, and `alt+left` has to be able to undo it (ADR
    /// 0114).
    pub(super) fn activate_splash_row(
        &mut self,
        number: u8,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        // The chosen row's `arg`, if the screen is up and that number names a
        // row. `None` here is "that number offers nothing" — a click that
        // arrives late, a stray digit — which is NOT an error.
        let wire = self.splash.as_ref().and_then(|s| {
            norte_frontend::splash::numbered(&s.sections)
                .into_iter()
                .find(|(i, _)| *i == number)
                .and_then(|(_, row)| row.arg.clone())
        });
        let target = wire
            .as_deref()
            .and_then(|w| norte_proto::VPath::parse(w).ok());
        // It is only a failure if the row DID name a place and that place
        // does not parse: we wrote it ourselves with `to_wire`, so getting
        // here is on us.
        let broken = wire.is_some() && target.is_none();
        let mut outgoing = self.close_splash();
        if let Some(target) = target {
            outgoing.extend(self.navigate(&target, Trail::Record, backend, mailbox));
        } else if broken {
            // And if the row named a place that does not parse, it is SAID.
            // It is a failure of ours — we wrote the row ourselves with
            // `to_wire` — but a screen that goes away without doing what the
            // row promised and without saying why reads as a key that does
            // not work. The terminal says this same thing
            // (`norte-tui/src/event_loop.rs`).
            self.status.message = Some(clamp_display(norte_i18n::t_in(
                self.lang,
                "err-invalid-path",
            )));
            outgoing.push(self.parche(vec![ViewChange::Status(self.status.clone())]));
        }
        (self.applied(), outgoing)
    }

    /// Removes the splash screen (a key, a click, or its deadline).
    ///
    /// Returns the patch only if something was showing: a close that sends
    /// empty patches spends sequence numbers nobody receives.
    pub(super) fn close_splash(&mut self) -> Vec<BridgeEnvelope<UiUpdate>> {
        if self.splash.take().is_none() {
            return Vec::new();
        }
        self.splash_until_ms = None;
        vec![self.parche_splash()]
    }

    /// The wizard, for the snapshot and for the patch.
    pub(super) fn vista_wizard(&self) -> Option<crate::dto::WizardView> {
        use crate::dto::{
            WizardButtonView, WizardFieldView, WizardPreviewRowView, WizardRowView, WizardSlotView,
            WizardStepView, WizardToggleView,
        };
        use norte_frontend::wizard::StepState;
        let w = self.wizard.as_ref()?;
        let lang = self.lang;
        let body = w.body(lang);
        let spec = w.preview();
        let (pw, ph) = (PREVIEW_W, PREVIEW_H);
        let slots = norte_frontend::wizard_preview::preview(
            &spec,
            norte_frontend::layout::Rect::new(0, 0, pw, ph),
            lang,
        );
        Some(crate::dto::WizardView {
            title: clamp_display(norte_i18n::t_in(lang, "wizard-title")),
            steps: w
                .steps(lang)
                .into_iter()
                .map(|(_, name, state)| WizardStepView {
                    name: clamp_display(name),
                    state: match state {
                        StepState::Done => "done",
                        StepState::Current => "current",
                        StepState::Pending => "pending",
                    }
                    .to_owned(),
                })
                .collect(),
            heading: clamp_display(body.heading),
            lead: clamp_display(body.lead),
            rows: body
                .rows
                .into_iter()
                .map(|r| WizardRowView {
                    label: clamp_display(r.label),
                    detail: clamp_display(r.detail),
                    keys: r.keys,
                })
                .collect(),
            cursor: body.cursor as u64,
            rows_focused: body.rows_focused,
            toggle: body.toggle.map(|t| WizardToggleView {
                label: t.label,
                options: t.options.into(),
                on: t.on as u64,
            }),
            // `masked` is bullets: the model never hands out the key.
            field: body.field.map(|f| WizardFieldView {
                label: f.label,
                masked: f.masked,
                focused: f.focused,
            }),
            status: clamp_display(body.status),
            buttons: body
                .buttons
                .iter()
                .map(|b| WizardButtonView {
                    id: b.id().to_owned(),
                    label: b.label(lang),
                })
                .collect(),
            focused_button: body.focused_button.map(|i| i as u64),
            preview: slots
                .into_iter()
                .map(|s| WizardSlotView {
                    x: s.rect.x,
                    y: s.rect.y,
                    w: s.rect.width,
                    h: s.rect.height,
                    kind: s.kind,
                    active: s.active,
                    rows: s
                        .rows
                        .into_iter()
                        .map(|r| WizardPreviewRowView {
                            icon: r.icon.to_owned(),
                            badge: r.badge.to_owned(),
                            name: r.name,
                            right: r.right,
                            dir: r.dir,
                            selected: r.selected,
                        })
                        .collect(),
                })
                .collect(),
            preview_w: pw,
            preview_h: ph,
            icons: spec.icons,
            hint: clamp_display(body.hint),
        })
    }

    fn parche_wizard(&mut self) -> BridgeEnvelope<UiUpdate> {
        let change = ViewChange::Wizard {
            wizard: self.vista_wizard(),
        };
        self.parche(vec![change])
    }

    /// A click on a row: what the model does with it (choose, and on a
    /// list step, go on).
    pub(super) fn activate_wizard_row(
        &mut self,
        row: u32,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(w) = self.wizard.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        let outcome = w.activate_row(row as usize);
        self.after_the_step(outcome, backend, mailbox)
    }

    /// A click on a step of the list: back to it, if it was answered.
    pub(super) fn wizard_jump(&mut self, step: u64) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(w) = self.wizard.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        // The index is into the steps SHOWN: with the language pinned
        // there is one fewer than `Step::ALL`.
        let shown = w.steps(self.lang);
        if let Some((s, ..)) = usize::try_from(step).ok().and_then(|i| shown.get(i)) {
            w.jump(*s);
        }
        (self.applied(), vec![self.parche_wizard()])
    }

    /// A click on a button, by the id the view gave it.
    pub(super) fn wizard_button(
        &mut self,
        id: &str,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(w) = self.wizard.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        // A button this step does not show is not pressed: the renderer
        // may be a patch behind.
        let Some(b) = Button::from_id(id).filter(|b| w.body(self.lang).buttons.contains(b)) else {
            return (self.applied(), Vec::new());
        };
        let outcome = w.press(b);
        self.after_the_step(outcome, backend, mailbox)
    }

    /// Text into the key field (typed or pasted).
    pub(super) fn wizard_type(&mut self, text: &str) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(w) = self.wizard.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        // A dialog on top owns what is typed: a passphrase pasted for it
        // must not end up in the AI key (and from there in the keyring).
        if !self.dialogs.is_empty() {
            return (Self::stale(StaleAction::Modal), Vec::new());
        }
        w.paste(text);
        (self.applied(), vec![self.parche_wizard()])
    }

    /// A click on one side of Look's toggle: seen at once.
    pub(super) fn wizard_toggle(
        &mut self,
        option: u64,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(w) = self.wizard.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        w.set_toggle(usize::from(option != 0));
        self.preview_the_theme(mailbox);
        (self.applied(), vec![self.parche_wizard()])
    }

    /// A key with the welcome open. FIXED keys, like the palette: there is
    /// no preset yet, that is exactly what is being asked. A printable key
    /// goes to the field, when the step has one.
    pub(super) fn key_in_wizard(
        &mut self,
        k: &crate::keys::KeyInput,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(w) = self.wizard.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        let outcome = match k.key.as_str() {
            "ArrowUp" | "up" | "Up" => {
                w.up();
                Outcome::Continue
            }
            "ArrowDown" | "down" | "Down" => {
                w.down();
                Outcome::Continue
            }
            "ArrowLeft" | "left" | "Left" => {
                w.left();
                Outcome::Continue
            }
            "ArrowRight" | "right" | "Right" => {
                w.right();
                Outcome::Continue
            }
            "Tab" | "tab" => {
                w.tab();
                Outcome::Continue
            }
            "Backspace" | "backspace" => {
                w.back();
                Outcome::Continue
            }
            "Enter" | "enter" => w.confirm(),
            "Escape" | "esc" => w.dismiss(),
            text if !k.ctrl && !k.alt && !k.meta && text.chars().count() == 1 => {
                if let Some(c) = text.chars().next() {
                    w.type_char(c);
                }
                Outcome::Continue
            }
            _ => return (self.applied(), Vec::new()),
        };
        self.after_the_step(outcome, backend, mailbox)
    }

    /// Look's theme, seen live while it is the step.
    fn preview_the_theme(&mut self, mailbox: &mpsc::Sender<Message>) {
        if let Some(name) = self.wizard.as_deref().and_then(Wizard::preview_theme) {
            self.apply_theme(&name, mailbox);
        }
    }

    /// What follows moving or confirming: the theme preview if it applies,
    /// and on finishing, writing and closing.
    fn after_the_step(
        &mut self,
        outcome: Outcome,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        match outcome {
            Outcome::Continue => {
                self.preview_the_theme(mailbox);
                (self.applied(), vec![self.parche_wizard()])
            }
            // The same call as Settings → AI's test, off the actor.
            Outcome::Test(spec, key) => {
                self.wizard_test_seq += 1;
                let seq = self.wizard_test_seq;
                let backend = Arc::clone(backend);
                let mailbox = mailbox.clone();
                tokio::spawn(async move {
                    let res = backend.ai_provider_test(spec, key).await;
                    let _ = mailbox
                        .send(Message::Background(Box::new(Background::WizardTested(
                            seq, res,
                        ))))
                        .await;
                });
                (self.applied(), vec![self.parche_wizard()])
            }
            // Written NOW (ADR 0188): rereading it is what switches the
            // language, so the questions after this one are read in it.
            Outcome::Language(tag) => {
                let name = norte_i18n::t_in(self.lang, "wizard-title");
                let write = norte_frontend::settings::PendingWrite::text("ui", "lang", &tag, name);
                let mut outgoing = vec![self.parche_wizard()];
                outgoing.extend(self.write_setting(write, mailbox).1);
                (self.applied(), outgoing)
            }
            done => {
                self.wizard = None;
                let mut outgoing = vec![self.parche_wizard()];
                outgoing.extend(self.finish_wizard(done, backend, mailbox));
                (self.applied(), outgoing)
            }
        }
    }

    /// The welcome's provider test answered. One for a test since replaced,
    /// or for a welcome since closed, is dropped.
    pub(super) fn wizard_tested(
        &mut self,
        seq: u64,
        res: Result<norte_proto::methods::AiProviderTestResult, Error>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        if seq != self.wizard_test_seq {
            return Vec::new();
        }
        let Some(w) = self.wizard.as_mut() else {
            return Vec::new();
        };
        let r = res.unwrap_or_else(|e| {
            tracing::debug!(error = %e, "ai.provider_test failed");
            norte_proto::methods::AiProviderTestResult::Unknown
        });
        w.apply_test(&r);
        vec![self.parche_wizard()]
    }

    /// The provider the welcome chose, saved like Settings → AI saves one:
    /// the status first (the plan needs the section), then key, table,
    /// reload. The answer lands in `ai_applied`, which says it.
    fn wizard_save_provider(
        &mut self,
        dialog: norte_frontend::ai_settings::ProviderDialog,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        use norte_frontend::ai_settings::{AiSection, AiWrite};
        let Some(dir) = self.user_write_dir() else {
            return self.say("host-no-config-dir");
        };
        let backend = Arc::clone(backend);
        let mailbox = mailbox.clone();
        tokio::spawn(async move {
            let err = |e: Error| norte_frontend::error::error_key(&e);
            let result = async {
                let status = backend.ai_status().await.map_err(err)?;
                let section = AiSection::from_status(&status);
                let mut plan = dialog
                    .save_plan(&section)
                    .map_err(norte_frontend::ai_settings::DialogError::key)?;
                if plan.ask_enable {
                    plan.writes.push(AiWrite::Set {
                        table: vec!["ai".to_owned()],
                        key: "enabled",
                        value: true.into(),
                    });
                }
                if let Some(key) = plan.secret {
                    let name = dialog.test_request().0.name;
                    backend
                        .ai_secret_set(name, key)
                        .await
                        .map_err(|e| norte_frontend::ai_settings::key_store_error_key(&e))?;
                }
                let writes = plan.writes;
                tokio::task::spawn_blocking(move || writes.iter().try_for_each(|w| w.apply(&dir)))
                    .await
                    .map_err(|_| err(Error::Internal { panic: true }))?
                    .map_err(|e| io_key(&e))?;
                backend.ai_reload().await.map_err(err)
            }
            .await;
            let status = backend.ai_status().await.ok();
            let done = super::settings_ai::AiApplied {
                result,
                status,
                done_key: "ai-saved",
                ask_enable: false,
                from_dialog: false,
            };
            let _ = mailbox
                .send(Message::Background(Box::new(Background::AiApplied(
                    Box::new(done),
                ))))
                .await;
        });
        Vec::new()
    }

    /// Writes what was chosen through the settings screen's path. With
    /// `Dismissed` it writes ONLY the current theme, so the file exists and
    /// it is not asked again. Icons go to the `file-icons` plugin through the
    /// daemon; without the plugin, the refusal is ignored.
    fn finish_wizard(
        &mut self,
        outcome: Outcome,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        // With `Dismissed`, the theme the wizard OPENED with is written: the
        // model carries it, so the terminal and the window write the same
        // thing (ADR 0077, revision B1).
        let tour = matches!(&outcome, Outcome::Done(c) if c.tour);
        let (preset, theme, layout, icons, updates, ai) = match outcome {
            Outcome::Done(c) => (
                c.preset,
                c.theme.or_else(|| Some("default".to_owned())),
                c.layout,
                c.icons,
                c.updates,
                c.ai,
            ),
            Outcome::Dismissed { keep_theme } => (None, Some(keep_theme), None, None, None, None),
            Outcome::Continue | Outcome::Language(_) | Outcome::Test(..) => {
                (None, None, None, None, None, None)
            }
        };
        let mut outgoing = Vec::new();
        // Seen at once, not at the next start: the reader just chose it
        // looking at its miniature.
        if let Some(tree) = layout.as_deref().and_then(|l| self.named_tree(l)) {
            outgoing.extend(self.apply_layout(tree, backend, mailbox).1);
        }
        if let Some(dialog) = ai {
            outgoing.extend(self.wizard_save_provider(dialog, backend, mailbox));
        }
        let name = norte_i18n::t_in(self.lang, "wizard-title");
        let mut writes = Vec::new();
        for (section, key, value) in [
            ("keymap", "preset", preset),
            ("ui", "theme", theme),
            ("ui", "layout", layout),
        ] {
            if let Some(v) = value {
                writes.push(norte_frontend::settings::PendingWrite::text(
                    section,
                    key,
                    &v,
                    name.clone(),
                ));
            }
        }
        if let Some(u) = updates {
            writes.push(norte_frontend::settings::PendingWrite::flag(
                "updates",
                "check",
                u,
                name.clone(),
            ));
        }
        for write in writes {
            let (_, envelopes) = self.write_setting(write, mailbox);
            outgoing.extend(envelopes);
        }
        if let Some(icons) = icons {
            let style = if icons { "emoji" } else { "ascii" };
            let backend = Arc::clone(backend);
            tokio::spawn(async move {
                if let Err(e) = backend
                    .plugin_set_config(
                        "file-icons".to_owned(),
                        "style".to_owned(),
                        style.to_owned(),
                    )
                    .await
                {
                    tracing::info!(error = %e, "no file-icons plugin: the wizard's icons do not apply");
                }
            });
        }
        // "Show me around": over the screen the reader just chose.
        if tour {
            outgoing.extend(self.open_tour().1);
        }
        outgoing
    }
}
