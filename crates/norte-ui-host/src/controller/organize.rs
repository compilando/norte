//! The ORGANIZE plan and its review (phase 8 of the WOW programme).
//!
//! Part of `controller`: these are methods of `State`, with the same
//! discipline as the rename plan next door (ADR 0086). The only writer is
//! still the actor.
//!
//! **What changes compared to its twin, and why.** Rename is reviewed as a
//! list of pairs because that is what it is; organize changes the directory's
//! SHAPE, so what is reviewed is a TREE — the same one the terminal paints,
//! computed by [`norte_frontend::organize::tree_lines`]. And there is no
//! verdict to wait for: the plan's token travels WITH the plan, so this
//! screen is born approvable instead of opening in `Pending`.

// Same imports as the parent, for the same reason as the rest of the pieces.
#[allow(clippy::wildcard_imports)]
use super::*;

/// The ORGANIZE plan under review (phase 8).
///
/// The twin of [`super::ai::RevisionIa`] without its most expensive field:
/// there is no verdict to wait for, because the plan's token came WITH the
/// plan. Everything else is identical, and on purpose — it is the same class
/// of screen and the same defense.
pub(super) struct RevisionOrganize {
    /// The directory it was planned over, as it is painted.
    dir_line: crate::dto::DialogLine,
    /// The already computed tree, which is what is reviewed.
    lines: Vec<norte_frontend::organize::TreeLine>,
    /// What saying yes does.
    answer: OrganizeAnswer,
    /// What the summary line says, already translated.
    summary: String,
    /// First visible line: the review is of the whole tree, by scrolling.
    first: usize,
    /// How far the reader has GOTTEN TO. Approving requires it.
    seen_until: usize,
    /// It has already been shown at least once, so the next key is an answer
    /// and not a key meant for somewhere else.
    acknowledged: bool,
    /// The epoch that requested it.
    epoch: u64,
}

impl RevisionOrganize {
    /// Whether this review is the answer to `approval_id`.
    pub(super) fn answers(&self, approval_id: u64) -> bool {
        matches!(self.answer, OrganizeAnswer::Decide { approval_id: id, .. } if id == approval_id)
    }
}

/// What approving an organize review does.
pub(super) enum OrganizeAnswer {
    /// Apply the plan this window asked for.
    Apply {
        /// The directory it was planned over.
        dir: VPath,
        /// The moves, exactly as the producer proposed them. This is what is
        /// sent to execute, and what `plan_hash` binds.
        moves: Vec<norte_proto::methods::OrganizeMove>,
        /// The token that has to be returned to apply it.
        plan_hash: norte_proto::methods::PlanHash,
    },
    /// Answer an agent's approval (#432): the plan is already bound to the
    /// approval in the core; yes and no go back as `policy.decide`.
    Decide {
        /// The approval being answered.
        approval_id: u64,
        /// The agent's session, for the agents panel's count.
        session: Option<String>,
    },
}

impl State {
    /// Requests an organize plan over the focused slot's directory.
    ///
    /// `organizer` chooses the producer: `None` is the model, `Some((plugin,
    /// organizer))` is an extension of kind `organizer`. Both end up at the
    /// SAME review, because what makes the operation safe is not where the
    /// names came from.
    ///
    /// **No instruction prompt**, unlike rename: what is being asked is "look
    /// at this directory and propose a shape", and an empty text box in front
    /// would suggest there is something to type.
    pub(super) fn request_organize_plan(
        &mut self,
        organizer: Option<(String, String)>,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        // Organize MUTATES (creates folders and moves), so the read-only lock
        // is checked on REQUESTING, not only on approving: showing a plan that
        // cannot be applied is promising work.
        if self.effects == crate::commands::Effects::SoloRead {
            return Self::no_mutates();
        }
        // Organizing is about a directory; a results tab has none (C6). The
        // palette's organizer rows come here without an `Effect`.
        if let Some(refused) = self.refuse_in_results_tab() {
            return refused;
        }
        self.epoch_organize += 1;
        let epoch = self.epoch_organize;
        let dir = self.slot().pane.dir().clone();
        // The directory's names, at REQUEST time: the tree needs to know
        // which folder already existed, and by the time the producer answers
        // the reader may be somewhere else. Only the ones that are TEXT — the
        // tree compares them against segments of a `proposed_rel`, which
        // travels UTF-8.
        let existing = self.slot().pane.existing_names();
        // A plugin does NOT list the directory (rule 9), so the names have to
        // be given to it by the caller: with an empty list, an organizer
        // answers — correctly — that it moves nothing. The model is the
        // opposite case: the engine lists for it, and there, empty DOES mean
        // "everything", with no cap to respect.
        let operable = self.slot().pane.organizable_names();
        if organizer.is_some() && operable.len() > norte_proto::methods::AI_RENAME_NAMES_MAX {
            self.status.message = Some(clamp_display(norte_i18n::t_in(
                self.lang,
                "msg-organize-too-many",
            )));
            let change = ViewChange::Status(self.status.clone());
            return (self.applied(), vec![self.parche(vec![change])]);
        }
        self.organize_in_flight = Some((epoch, dir.clone(), existing));
        let backend2 = Arc::clone(backend);
        let mailbox2 = mailbox.clone();
        tokio::spawn(async move {
            let request = match organizer {
                Some((plugin, org)) => backend2.plugin_organize_plan(plugin, org, dir, operable),
                None => backend2.ai_organize_plan(dir, String::new(), Vec::new()),
            };
            let res = (tokio::time::timeout(DEADLINE_IA, request).await)
                .unwrap_or(Err(Error::ProviderUnavailable { retryable: true }));
            let _ = mailbox2
                .send(Message::Background(Box::new(Background::PlanOrganize(
                    epoch,
                    Box::new(res),
                ))))
                .await;
        });
        // And it is SAID that it is being requested: without this the gesture
        // produces nothing visible and the reader repeats it, which is what
        // exposes the race between two requests.
        self.status.message = Some(clamp_display(norte_i18n::t_in(
            self.lang,
            "msg-organize-running",
        )));
        let change = ViewChange::Status(self.status.clone());
        (self.applied(), vec![self.parche(vec![change])])
    }

    /// What the producer answered, checked before showing it.
    ///
    /// The belts are for INGESTION and reject IN BULK: a plan bigger than
    /// what a directory can hold gives away a hostile daemon inflating the
    /// response, and a plan without a token cannot be approved — opening it
    /// would promise a button that can do nothing.
    pub(super) fn apply_organize_plan(
        &mut self,
        epoch: u64,
        res: Result<norte_proto::methods::AiOrganizePlanResult, Error>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        // The request in flight has to be THIS one. `take_if` and not
        // `take().filter(...)`: emptying the slot before checking would let an
        // old response take the live request down with it.
        let Some((_, dir, existing)) = self.organize_in_flight.take_if(|(e, _, _)| *e == epoch)
        else {
            return Vec::new();
        };
        let plan = match res {
            Ok(p) => p,
            Err(e) => {
                return self.say_from_organize(epoch, norte_frontend::error::error_key(&e));
            }
        };
        // The producer said WHY it does not propose (#332). The phrase
        // arrives already masked and clamped by the daemon: here it is shown,
        // not interpreted.
        if let Some(why) = plan.refused {
            self.status.message = Some(clamp_display(norte_i18n::ta_in(
                self.lang,
                "msg-rename-plan-refused",
                &[("why", &why)],
            )));
            let mut changes = vec![ViewChange::Status(self.status.clone())];
            if self
                .revision_organize
                .take_if(|r| r.epoch == epoch)
                .is_some()
            {
                changes.push(ViewChange::Organize { organize: None });
            }
            return vec![self.parche(changes)];
        }
        if plan.moves.is_empty() {
            return self.say_from_organize(epoch, "msg-organize-empty");
        }
        if plan.moves.len() > norte_frontend::MAX_AI_PLAN_ENTRIES {
            return self.say_from_organize(epoch, "msg-organize-invalid-plan");
        }
        let Some(plan_hash) = plan.plan_hash else {
            return self.say_from_organize(epoch, "msg-organize-invalid-plan");
        };
        // An agent's review on screen is a decision pending: replacing it
        // would leave the agent unanswered until its TTL.
        if self
            .revision_organize
            .as_ref()
            .is_some_and(|r| matches!(r.answer, OrganizeAnswer::Decide { .. }))
        {
            return self.say_from_organize(epoch, "msg-organize-hidden");
        }
        let lines = norte_frontend::organize::tree_lines(&plan.moves, &existing);
        let (folders, files) = norte_frontend::organize::summary(&lines);
        let summary = clamp_display(norte_i18n::ta_in(
            self.lang,
            "modal-organize-summary",
            &[
                ("dirs", &folders.to_string()),
                ("files", &files.to_string()),
            ],
        ));
        let dir_line = {
            let (displayable, hostile) = norte_frontend::path_display(&dir);
            crate::dto::DialogLine {
                text: clamp_display(displayable),
                hostile,
            }
        };
        self.revision_organize = Some(RevisionOrganize {
            dir_line,
            lines,
            answer: OrganizeAnswer::Apply {
                dir,
                moves: plan.moves,
                plan_hash,
            },
            summary,
            first: 0,
            seen_until: norte_frontend::organize::ORGANIZE_LINE_LIMIT,
            acknowledged: false,
            epoch,
        });
        self.status.message = None;
        let changes = vec![
            ViewChange::Organize {
                organize: self.vista_organize(),
            },
            ViewChange::Status(self.status.clone()),
        ];
        vec![self.parche(changes)]
    }

    /// The review's projection, or `None` if there is none.
    ///
    /// The names are proposed by a third party over names anyone could have
    /// typed: they go through canonical sanitizing, and each line says
    /// whether what is painted differs from the real thing.
    pub(super) fn vista_organize(&self) -> Option<crate::dto::OrganizeView> {
        use norte_frontend::organize::{ORGANIZE_LINE_LIMIT, TreeKind};

        let r = self.revision_organize.as_ref()?;
        let line = |text: &str| {
            let (displayable, hostile) = norte_frontend::display_name(text.as_bytes());
            crate::dto::DialogLine {
                text: clamp_display(displayable),
                hostile,
            }
        };
        let total = r.lines.len();
        let last = (r.first + ORGANIZE_LINE_LIMIT).min(total);
        let window = r.lines[r.first..last]
            .iter()
            .map(|l| crate::dto::OrganizeLineView {
                depth: u32::try_from(l.depth).unwrap_or(u32::MAX),
                text: line(&l.text),
                kind: match l.kind {
                    TreeKind::NewDir => crate::dto::OrganizeLineKind::NewDir,
                    TreeKind::ExistingDir => crate::dto::OrganizeLineKind::ExistingDir,
                    TreeKind::Moved => crate::dto::OrganizeLineKind::Moved,
                },
            })
            .collect();
        // What is HIDDEN does not sneak through clean: if a line outside the
        // window paints differently from its bytes, the indicator says so.
        // Without this the flag would only exist for what is visible, and it
        // takes just putting the altered line at position twelve.
        let hidden_hostile = r.lines.iter().enumerate().any(|(i, l)| {
            (i < r.first || i >= last) && norte_frontend::display_name(l.text.as_bytes()).1
        });
        Some(crate::dto::OrganizeView {
            dir: r.dir_line.clone(),
            lines: window,
            first_visible: r.first as u64,
            total: total as u64,
            // Translated HERE and not in the renderer, for the same reason as
            // the rename plan's note: the catalogue that crosses the bridge
            // carries the strings already formatted and with no arguments.
            more_note: if total > ORGANIZE_LINE_LIMIT {
                clamp_display(norte_i18n::ta_in(
                    self.lang,
                    "modal-ai-rename-more",
                    &[("shown", &last.to_string()), ("total", &total.to_string())],
                ))
            } else {
                String::new()
            },
            hidden_hostile,
            summary: r.summary.clone(),
            seen_all: r.seen_until >= total,
        })
    }

    /// The review's keys: walking, discarding, and approving.
    ///
    /// Same discipline as the rename review, and for the same two reasons: a
    /// chord with a modifier was meant elsewhere, and the FIRST key only
    /// acknowledges the screen — this one opens on its own, tens of seconds
    /// after the gesture that requested it, and it keeps the keyboard.
    pub(super) fn key_in_organize_review(
        &mut self,
        k: &crate::keys::KeyInput,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        if k.ctrl || k.alt || k.meta {
            return (
                ActionAck::Unavailable {
                    reason_key: "host-key-unmapped".to_owned(),
                },
                Vec::new(),
            );
        }
        let acknowledged = self
            .revision_organize
            .as_ref()
            .is_some_and(|r| r.acknowledged);
        if !acknowledged && k.key != "Escape" && k.key != "esc" {
            if let Some(r) = self.revision_organize.as_mut() {
                r.acknowledged = true;
            }
            self.status.message = Some(clamp_display(norte_i18n::t_in(
                self.lang,
                "host-plan-acknowledge",
            )));
            let changes = vec![
                ViewChange::Organize {
                    organize: self.vista_organize(),
                },
                ViewChange::Status(self.status.clone()),
            ];
            return (self.applied(), vec![self.parche(changes)]);
        }
        let total = self.revision_organize.as_ref().map_or(0, |r| r.lines.len());
        let window = norte_frontend::organize::ORGANIZE_LINE_LIMIT;
        let cap = total.saturating_sub(window);
        let page = i64::try_from(window).unwrap_or(1);
        let move_by = |r: &mut RevisionOrganize, delta: i64| {
            let target = i64::try_from(r.first).unwrap_or(0).saturating_add(delta);
            r.first = usize::try_from(target.max(0)).unwrap_or(0).min(cap);
            // HIGH watermark: going back up does not un-read what was read.
            r.seen_until = r.seen_until.max((r.first + window).min(total));
        };
        match k.key.as_str() {
            "ArrowDown" | "j" => {
                if let Some(r) = self.revision_organize.as_mut() {
                    move_by(r, 1);
                }
            }
            "ArrowUp" | "k" => {
                if let Some(r) = self.revision_organize.as_mut() {
                    move_by(r, -1);
                }
            }
            "PageDown" => {
                if let Some(r) = self.revision_organize.as_mut() {
                    move_by(r, page);
                }
            }
            "PageUp" => {
                if let Some(r) = self.revision_organize.as_mut() {
                    move_by(r, -page);
                }
            }
            "Escape" | "n" | "N" => return self.close_revision_organize(backend),
            // `Enter` does NOT approve, for the same reason as the rename
            // review: this screen opens on its own, and `Enter` is the key
            // that was being used to walk the tree while the producer was
            // thinking.
            "y" | "Y" => return self.approve_revision_organize(backend, mailbox),
            _ => {
                return (
                    ActionAck::Unavailable {
                        reason_key: "host-key-unmapped".to_owned(),
                    },
                    Vec::new(),
                );
            }
        }
        let change = ViewChange::Organize {
            organize: self.vista_organize(),
        };
        (self.applied(), vec![self.parche(vec![change])])
    }

    /// Walks the tree with a mouse gesture (the wheel, or a button).
    ///
    /// It exists apart from the keys for the same reason as the decide
    /// button: approving requires having reached the end, and without a way
    /// to walk with the mouse that requirement turned the screen into one a
    /// keyboardless reader could never approve. It moves the SAME watermark
    /// as the keys — reading with the wheel is reading.
    pub(super) fn walk_organize(
        &mut self,
        down: bool,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let total = self.revision_organize.as_ref().map_or(0, |r| r.lines.len());
        let window = norte_frontend::organize::ORGANIZE_LINE_LIMIT;
        let cap = total.saturating_sub(window);
        let Some(r) = self.revision_organize.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        r.first = if down {
            (r.first + 1).min(cap)
        } else {
            r.first.saturating_sub(1)
        };
        r.seen_until = r.seen_until.max((r.first + window).min(total));
        let change = ViewChange::Organize {
            organize: self.vista_organize(),
        };
        (self.applied(), vec![self.parche(vec![change])])
    }

    /// Answers the review with a gesture AIMED at it (a button), which does
    /// not need the acknowledgment a key does.
    pub(super) fn decide_revision_organize(
        &mut self,
        approve: bool,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(r) = self.revision_organize.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        let first = !std::mem::replace(&mut r.acknowledged, true);
        // An AGENT's review opens on its own, under a click that may
        // already be on its way: the first yes only acknowledges it, as in
        // the plain approval dialog. No stays immediate.
        if approve && first && matches!(r.answer, OrganizeAnswer::Decide { .. }) {
            self.status.message = Some(clamp_display(norte_i18n::t_in(
                self.lang,
                "host-plan-acknowledge",
            )));
            let change = ViewChange::Status(self.status.clone());
            return (self.applied(), vec![self.parche(vec![change])]);
        }
        if approve {
            self.approve_revision_organize(backend, mailbox)
        } else {
            self.close_revision_organize(backend)
        }
    }

    /// Discards the plan without applying anything. An agent's is DENIED:
    /// leaving it waiting on an answer that never comes is worse than a no.
    pub(super) fn close_revision_organize(
        &mut self,
        backend: &Arc<dyn HostBackend>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        if let Some(RevisionOrganize {
            answer: OrganizeAnswer::Decide { approval_id, .. },
            ..
        }) = self.revision_organize
        {
            let backend = Arc::clone(backend);
            tokio::spawn(async move {
                let _ = backend.policy_decide(approval_id, false).await;
            });
        }
        self.drop_revision_organize()
    }

    /// Takes the review off the screen, answering nothing.
    fn drop_revision_organize(&mut self) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        // Neither the epoch is bumped nor `organize_in_flight` touched, for
        // the same reason as in the rename review: whatever is there is a
        // LATER request, and releasing it here would kill it silently.
        self.revision_organize = None;
        let change = ViewChange::Organize { organize: None };
        (self.applied(), vec![self.parche(vec![change])])
    }

    /// Opens an agent's organize approval as the organize review (#432,
    /// ADR 0206): the tree, walked to the end before yes is possible.
    ///
    /// `None` when there is no plan in the request or a review is already
    /// on screen; the caller then opens the plain approval dialog, which
    /// still says how many paths the decision covers.
    pub(super) fn open_organize_approval(
        &mut self,
        req: &norte_proto::methods::PolicyApprovalRequired,
    ) -> Option<Vec<BridgeEnvelope<UiUpdate>>> {
        let plan = req.detail.organize.as_ref()?;
        if self.revision_organize.is_some() || plan.moves.is_empty() {
            return None;
        }
        let lines = norte_frontend::organize::tree_lines(&plan.moves, &plan.existing);
        let (folders, files) = norte_frontend::organize::summary(&lines);
        let hidden = plan.moves_total.saturating_sub(plan.moves.len() as u64);
        let who = req.session.as_deref().map_or_else(
            || "?".to_owned(),
            |s| norte_frontend::display_name(s.as_bytes()).0,
        );
        let ttl = if req.ttl_ms > 0 {
            req.ttl_ms.div_ceil(1000).to_string()
        } else {
            "?".to_owned()
        };
        let summary = clamp_display(norte_i18n::ta_in(
            self.lang,
            "modal-organize-approval-summary",
            &[
                ("agent", &who),
                ("dirs", &folders.to_string()),
                ("files", &files.to_string()),
                ("hidden", &hidden.to_string()),
                ("s", &ttl),
            ],
        ));
        let dir_line = {
            let masked = norte_encoding::mask_terminal_hazards(&plan.dir);
            crate::dto::DialogLine {
                text: clamp_display(masked),
                hostile: norte_frontend::redacted_hostile(&plan.dir),
            }
        };
        // An epoch no request of this window carries: a late answer to one
        // of them must never close an agent's review without answering it.
        let epoch = u64::MAX;
        self.revision_organize = Some(RevisionOrganize {
            dir_line,
            lines,
            answer: OrganizeAnswer::Decide {
                approval_id: req.approval_id,
                session: req.session.clone(),
            },
            summary,
            first: 0,
            seen_until: norte_frontend::organize::ORGANIZE_LINE_LIMIT,
            acknowledged: false,
            epoch,
        });
        let change = ViewChange::Organize {
            organize: self.vista_organize(),
        };
        Some(vec![self.parche(vec![change])])
    }

    /// Closes the review of an approval whose TTL ran out. `true` if it was
    /// that one.
    pub(super) fn expire_organize_approval(&mut self, approval_id: u64) -> bool {
        let is_it = matches!(
            self.revision_organize,
            Some(RevisionOrganize {
                answer: OrganizeAnswer::Decide { approval_id: id, .. },
                ..
            }) if id == approval_id
        );
        if is_it {
            self.revision_organize = None;
        }
        is_it
    }

    /// Approves the plan: ONE Task for the whole batch, a single undo.
    ///
    /// With the `plan_hash` that came WITH the plan, so what runs is exactly
    /// what was shown — if the directory changed underneath, the core answers
    /// `PlanStale` and moves nothing.
    pub(super) fn approve_revision_organize(
        &mut self,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(r) = self.revision_organize.as_ref() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        // The second lock, here too: approving runs N moves and creates
        // folders.
        // An agent's plan too, like the plain approval dialog: a read-only
        // window can say no (closing denies), never yes.
        if self.effects == crate::commands::Effects::SoloRead {
            return Self::no_mutates();
        }
        if r.seen_until < r.lines.len() {
            // And it says WHICH thing is missing: "you haven't read it all"
            // is fixed one way and "cannot be done" another.
            return (
                ActionAck::Unavailable {
                    reason_key: "host-plan-unseen".to_owned(),
                },
                Vec::new(),
            );
        }
        match &r.answer {
            OrganizeAnswer::Apply {
                dir,
                moves,
                plan_hash,
            } => {
                let (dir, moves, hash) = (dir.clone(), moves.clone(), plan_hash.clone());
                let affected = vec![dir.clone()];
                let backend2 = Arc::clone(backend);
                let mailbox2 = mailbox.clone();
                tokio::spawn(async move {
                    let message = match backend2.organize(dir, moves, hash).await {
                        Ok(task) => Message::TaskNew(Box::new((task, affected, None))),
                        Err(e) => Message::TaskFailed(Box::new(e)),
                    };
                    let _ = mailbox2.send(message).await;
                });
            }
            OrganizeAnswer::Decide {
                approval_id,
                session,
            } => {
                let approval_id = *approval_id;
                let session = session.clone();
                super::launch_approval(approval_id, backend, mailbox);
                if let Some(s) = session {
                    self.agency.sessions.approved(&s);
                    if self.agency.panel {
                        let (ack, mut out) = self.drop_revision_organize();
                        let change = ViewChange::Agents {
                            agents: self.vista_agents(),
                        };
                        out.push(self.parche(vec![change]));
                        return (ack, out);
                    }
                }
            }
        }
        self.drop_revision_organize()
    }

    /// Says it on the status bar and opens nothing. Closes THIS epoch's
    /// review if there was one: a plan that could not be requested does not
    /// leave half a screen open, and closing whatever was there would throw
    /// away a good plan because a later request failed.
    fn say_from_organize(&mut self, epoch: u64, key: &str) -> Vec<BridgeEnvelope<UiUpdate>> {
        self.status.message = Some(clamp_display(norte_i18n::t_in(self.lang, key)));
        let mut changes = vec![ViewChange::Status(self.status.clone())];
        if self
            .revision_organize
            .take_if(|r| r.epoch == epoch)
            .is_some()
        {
            changes.push(ViewChange::Organize { organize: None });
        }
        vec![self.parche(changes)]
    }
}
