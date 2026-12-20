use super::*;

// ---------------------------------------------------------------------------
// The assistant panel in the window (ADR 0186): the same model as the
// terminal; Apply goes through the order line's executor.
// ---------------------------------------------------------------------------

use norte_proto::methods::AiChatTurn;

fn ctrl_g() -> UiAction {
    UiAction::Key(norte_ui_host::keys::KeyInput {
        key: "g".to_owned(),
        ctrl: true,
        alt: false,
        shift: false,
        meta: false,
    })
}

fn assistant_of(s: &norte_ui_host::ViewSnapshot) -> Option<&norte_ui_host::dto::AssistantSlotView> {
    s.slots.iter().find_map(|v| match v {
        SlotView::Assistant(a) => Some(&**a),
        _ => None,
    })
}

fn with_turn(turn: Option<AiChatTurn>) -> Arc<Fake> {
    let mut f = Fake {
        ai_turn: turn,
        ..Fake::default()
    };
    f.put(
        "mem:///casa",
        vec![(b"docs".to_vec(), true), (b"notas.txt".to_vec(), false)],
    );
    Arc::new(f)
}

async fn ask(
    h: &UiHost,
    sub: &mut norte_ui_host::UiSubscription,
    text: &str,
) -> norte_ui_host::ViewSnapshot {
    h.dispatch(ctrl_g()).await.expect("host alive");
    for c in format!("@{text}").chars() {
        h.dispatch(press(&c.to_string())).await.expect("host alive");
    }
    h.dispatch(press("Enter")).await.expect("host alive");
    wait_snapshot(h, sub, "the turn lands", |s| {
        assistant_of(s).is_some_and(|a| !a.pending && a.turns.len() >= 2)
    })
    .await
}

/// `@` in the box opens the panel and the turn lands in it.
#[tokio::test]
async fn at_opens_the_panel_and_the_turn_lands() {
    let turn = AiChatTurn::Order {
        text: "sel *.txt | trash".into(),
        note: "trashes the notes".into(),
    };
    let (h, _snap) = host_tree(with_turn(Some(turn))).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "tira las notas").await;
    let a = assistant_of(&snap).expect("the panel is open");
    assert_eq!(a.turns[0].kind, "reader");
    assert_eq!(a.turns[1].kind, "order");
    assert_eq!(a.turns[1].text, "sel *.txt | trash");
    assert_eq!(a.turns[1].note, "trashes the notes");
}

/// Apply goes through the order line: the delete dialog asks first.
#[tokio::test]
async fn apply_opens_the_usual_confirmation() {
    let turn = AiChatTurn::Order {
        text: "sel *.txt | trash".into(),
        note: String::new(),
    };
    let (h, _snap) = host_tree(with_turn(Some(turn))).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "tira las notas").await;
    let slot_id = assistant_of(&snap).expect("open").slot_id;
    h.dispatch(UiAction::AssistantApply { slot_id, turn: 1 })
        .await
        .expect("host alive");
    let snap = wait_snapshot(&h, &mut sub, "the dialog opens", |s| !s.dialogs.is_empty()).await;
    assert!(!snap.dialogs.is_empty(), "the trash asks first");
}

/// A command turn is projected with its shell, and Apply opens it in a NEW
/// terminal tab named for what it is — never in a shell already there. The
/// pane here is `mem://`, not local: the tab starts in the home folder
/// rather than refusing, because a system command does not need the pane's
/// folder.
#[cfg(unix)]
#[tokio::test]
async fn applying_a_command_turn_starts_a_terminal_tab_with_the_line() {
    let turn = AiChatTurn::Command {
        shell: "sh".into(),
        line: "echo hi".into(),
        why: "Says hi.".into(),
    };
    let (h, _snap) = host_tree(with_turn(Some(turn))).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "say hi").await;
    let a = assistant_of(&snap).expect("open");
    assert_eq!(a.turns[1].kind, "command");
    assert_eq!(a.turns[1].text, "echo hi");
    assert_eq!(a.turns[1].note, "Says hi.");
    assert_eq!(a.turns[1].shell, "sh");
    assert_eq!(a.turns[0].shell, "", "only a command carries one");
    let slot_id = a.slot_id;
    h.dispatch(UiAction::AssistantApply { slot_id, turn: 1 })
        .await
        .expect("host alive");
    let label = norte_i18n::t_in(norte_i18n::Lang::Es, "assistant-open-terminal");
    let t = super::terminals::terminal_until(&mut sub, |t| {
        t.instances
            .iter()
            .any(|i| i.name.as_deref() == Some(label.as_str()))
    })
    .await;
    assert_eq!(t.instances.len(), 1, "one new tab, nothing else");
}

/// Review Focus 5 in the window: after the active pane changes — a click, no
/// `cd` — the order says it was written for another folder.
#[tokio::test]
async fn an_order_written_elsewhere_says_so_after_the_focus_moves() {
    let turn = AiChatTurn::Order {
        text: "sel *.txt | cp >other".into(),
        note: String::new(),
    };
    let mut f = Fake {
        ai_turn: Some(turn),
        ..Fake::default()
    };
    f.put(
        "mem:///casa",
        vec![(b"docs".to_vec(), true), (b"notas.txt".to_vec(), false)],
    );
    f.put("mem:///casa/docs", vec![(b"a.md".to_vec(), false)]);
    let (h, _snap) = super::transfers::two_panes_with_separate_destination(Arc::new(f)).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "copia las notas").await;
    assert_eq!(assistant_of(&snap).expect("open").turns[1].written_for, "");
    h.dispatch(UiAction::FocusSlot { slot_id: 2 })
        .await
        .expect("host alive");
    let snap = wait_snapshot(&h, &mut sub, "the panel is projected again", |s| {
        assistant_of(s).is_some_and(|a| !a.turns[1].written_for.is_empty())
    })
    .await;
    assert!(
        !assistant_of(&snap).expect("open").turns[1]
            .written_for
            .is_empty()
    );
}

/// Opening the panel gives it the keyboard (the active role), as in the
/// terminal.
#[tokio::test]
async fn opening_the_panel_gives_it_the_keyboard() {
    let (h, _snap) = host_tree(with_turn(None)).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "hola").await;
    let id = assistant_of(&snap).expect("open").slot_id;
    let role = snap
        .layout
        .placements
        .iter()
        .find(|p| p.slot_id == id)
        .and_then(|p| p.role);
    assert_eq!(
        role,
        Some(norte_ui_host::dto::SlotRole::Active),
        "the assistant is the active slot"
    );
}

/// With no assistant the panel says how to turn it on.
#[tokio::test]
async fn no_assistant_shows_how_to_turn_it_on() {
    let (h, _snap) = host_tree(with_turn(None)).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "hola").await;
    let a = assistant_of(&snap).expect("open");
    assert_eq!(a.turns[1].kind, "failed");
    assert!(a.turns[1].text.contains("F11"), "{}", a.turns[1].text);
}

/// Model text arrives masked: no control or bidi character reaches the DOM.
#[tokio::test]
async fn model_text_arrives_masked() {
    let turn = AiChatTurn::Answer {
        text: "ok \u{1b}]2;x\u{7} \u{202e} fin".into(),
    };
    let (h, _snap) = host_tree(with_turn(Some(turn))).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "hola").await;
    let text = &assistant_of(&snap).expect("open").turns[1].text;
    assert!(text.ends_with("fin"));
    assert!(
        text.chars().all(|c| !norte_encoding::is_terminal_hazard(c)),
        "{text:?}"
    );
}

/// A line break is not a hazard: a multi-line answer, and the setup help,
/// keep their lines instead of a `�` where each break was. Everything else
/// is still masked.
#[tokio::test]
async fn line_breaks_survive_the_mask() {
    let turn = AiChatTurn::Answer {
        text: "uno\r\ndos\n\u{1b}tres".into(),
    };
    let (h, _snap) = host_tree(with_turn(Some(turn))).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "hola").await;
    let text = &assistant_of(&snap).expect("open").turns[1].text;
    assert_eq!(text, "uno\ndos\n\u{FFFD}tres");

    let (h, _snap) = host_tree(with_turn(None)).await;
    let mut sub = h.subscribe();
    let snap = ask(&h, &mut sub, "hola").await;
    let help = &assistant_of(&snap).expect("open").turns[1].text;
    assert!(!help.contains('\u{FFFD}'), "{help:?}");
    assert_eq!(help.lines().count(), 2, "{help:?}");
}

/// `assistant_cancel` stops waiting: the panel says "cancelled" at once,
/// and the answer that comes later is dropped.
#[tokio::test]
async fn cancel_stops_waiting_and_drops_the_late_answer() {
    let gate = Arc::new(backend_fake::Gate::default());
    let mut f = Fake {
        ai_turn: Some(AiChatTurn::Answer {
            text: "late".into(),
        }),
        gate_chat: Some(Arc::clone(&gate)),
        ..Fake::default()
    };
    f.put("mem:///casa", vec![(b"notas.txt".to_vec(), false)]);
    let (h, _snap) = host_tree(Arc::new(f)).await;
    let mut sub = h.subscribe();
    h.dispatch(ctrl_g()).await.expect("host alive");
    for c in "@hola".chars() {
        h.dispatch(press(&c.to_string())).await.expect("host alive");
    }
    h.dispatch(press("Enter")).await.expect("host alive");
    let snap = wait_snapshot(&h, &mut sub, "thinking", |s| {
        assistant_of(s).is_some_and(|a| a.pending)
    })
    .await;
    let slot_id = assistant_of(&snap).expect("open").slot_id;
    h.dispatch(UiAction::AssistantCancel { slot_id })
        .await
        .expect("host alive");
    let snap = wait_snapshot(&h, &mut sub, "cancelled", |s| {
        assistant_of(s).is_some_and(|a| !a.pending)
    })
    .await;
    let a = assistant_of(&snap).expect("open");
    assert_eq!(a.turns.last().map(|t| t.kind.as_str()), Some("failed"));
    let turns = a.turns.len();
    gate.open();
    settle().await;
    let snap = crate::sync::next_snapshot_after_resync(&h, &mut sub).await;
    let a = assistant_of(&snap).expect("open");
    assert_eq!(a.turns.len(), turns, "the late answer is dropped");
    assert!(a.turns.iter().all(|t| t.text != "late"));
}
