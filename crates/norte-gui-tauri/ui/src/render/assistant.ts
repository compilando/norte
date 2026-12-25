// The assistant panel's painter (bridge 116, ADR 0186). The host sends the
// turns already sanitized; this paints them with `textContent` only — model
// text is never HTML — and keeps its own composer across repaints, so a turn
// landing while the reader types does not steal the caret.
//
// It reads as a console: the reader's lines behind a prompt, the model's
// answers indented under them, an order as a command block with its own
// Apply, and the composer docked at the foot like a shell's prompt line.

import { keyAction, keyName } from "../keys";
import type { Screen } from "../render";
import type {
  AssistantAskView,
  AssistantSkillView,
  AssistantSlotView,
  AssistantTurnView,
  MentionItemView,
} from "../types";
import type { SlotDom } from "./dom";

/** The docked prompt line: its field, the skills `/` and the mentions `@`
 *  offer, the panes it works on, the hint. */
interface Composer {
  root: HTMLElement;
  input: HTMLInputElement;
  picker: HTMLElement;
  context: HTMLElement;
  hint: HTMLElement;
}

/** How many skills the picker lists at once. */
const PICKER_ROWS = 5;

const composers = new WeakMap<SlotDom, Composer>();
const wasActive = new WeakMap<SlotDom, boolean>();
/** The latest view of each panel: the field's handlers outlive the paint
 *  that created them. */
const views = new WeakMap<SlotDom, AssistantSlotView>();
/** What the field sent, and the number the next turn would get then: it is
 *  emptied only once the host took it — a refused send keeps the text. */
const sent = new WeakMap<SlotDom, { text: string; from: number }>();

/** The host took `text`: a turn is in flight, or the reader's line landed
 *  at `from` or later (the assistant off answers at once, never pending).
 *  By number, not by count — at the cap the count stays put. */
function taken(slot: AssistantSlotView, text: string, from: number): boolean {
  const first = slot.first ?? 0;
  return (
    slot.pending ||
    slot.turns.some(
      (t, i) => first + i >= from && t.kind === "reader" && t.text.trim() === text.trim(),
    )
  );
}
/** What the turn list on screen was painted from: an identical view keeps
 *  the list, and with it whatever the reader is selecting. */
const painted = new WeakMap<SlotDom, string>();
/** The last press on the panel landed on the turns: the reader is
 *  selecting, and the field must not take the focus (and the selection). */
const pressedTurns = new WeakMap<SlotDom, boolean>();
/** A "no" to a command is being explained (ADR 0201): the field takes the
 *  note, Enter sends it with the no, Esc sends a plain no. */
const noting = new WeakMap<SlotDom, boolean>();
/** What the field held before the note took it: given back when the note
 *  ends, sent or not — a note left behind would be sent as a message. */
const draftBeforeNote = new WeakMap<SlotDom, string>();

/** The note is over: the field gets back what it held before. */
function stopNoting(dom: SlotDom, input: HTMLInputElement): void {
  if (noting.get(dom) !== true) {
    return;
  }
  noting.delete(dom);
  input.value = draftBeforeNote.get(dom) ?? "";
  draftBeforeNote.delete(dom);
}

/** What a command card runs, as one text: the line, or a script's rows. */
const askedCode = (ask: AssistantAskView | null | undefined): string =>
  (ask?.body ?? []).length > 0 ? (ask?.body ?? []).join("\n") : (ask?.command ?? "");

/** A command card is up: its "no" asks why first. */
const commandAsked = (slot: AssistantSlotView | undefined): boolean =>
  askedCode(slot?.ask) !== "";

/** Turn the field into the note of a "no" to the command on the card. */
function startNoting(this: Screen, dom: SlotDom): void {
  const composer = composers.get(dom);
  if (composer === undefined) {
    return;
  }
  if (noting.get(dom) !== true) {
    draftBeforeNote.set(dom, composer.input.value);
  }
  noting.set(dom, true);
  composer.input.value = "";
  composer.input.readOnly = false;
  composer.input.placeholder = this.t("assistant-note-prompt");
  composer.input.focus();
}

/** Whether Apply acts on `turn`: an order, a system command, or steps whose
 *  find counted something (bridge 127). */
function actionable(turn: AssistantTurnView | undefined): boolean {
  if (turn === undefined) {
    return false;
  }
  return (
    turn.kind === "order" ||
    turn.kind === "command" ||
    (turn.kind === "steps" && (turn.found ?? "") !== "") ||
    (turn.kind === "imported" && (turn.undo ?? "") !== "")
  );
}

/** The index of the newest turn Apply acts on, or -1. */
export function lastActionable(slot: AssistantSlotView): number {
  for (let i = slot.turns.length - 1; i >= 0; i--) {
    if (actionable(slot.turns[i])) {
      return i;
    }
  }
  return -1;
}

/** A `/name` or an `@mention` is being typed at the end of the line: Tab
 *  completes it (`norte_frontend::assistant::Assistant::completing`). */
export const completing = (typed: string): boolean =>
  (typed.startsWith("/") && !/\s/.test(typed)) || mentionQuery(typed) !== null;

/** The skills `/` could be while a name is typed — every one, for Tab to
 *  know whether a single one matches. None once a space follows it. */
export function skillMatches(
  slot: AssistantSlotView,
  typed: string,
): AssistantSkillView[] {
  if (!typed.startsWith("/") || /\s/.test(typed)) {
    return [];
  }
  const prefix = typed.slice(1);
  return (slot.skills ?? []).filter((s) => s.name.startsWith(prefix));
}

/** A skill `/` may complete: a broken one is shown, with why, and that is
 *  all. */
const usable = (s: AssistantSkillView): boolean => (s.broken ?? "") === "";

/** The mention being typed at the end of the field: where its `@` is, the
 *  category word that narrows it, and what follows. The category words are
 *  English in every language (ADR 0204), as the mentions themselves. */
interface MentionQuery {
  at: number;
  kind: MentionItemView["kind"] | null;
  prefix: string;
}

const CATEGORIES: Record<string, MentionItemView["kind"]> = {
  file: "file",
  folder: "dir",
  pane: "pane",
};

export function mentionQuery(typed: string): MentionQuery | null {
  const m = /(?:^|\s)@(?:(file|folder|pane) )?(\S*)$/.exec(typed);
  if (m === null) {
    return null;
  }
  const word = m[1];
  const prefix = m[2] ?? "";
  return {
    at: typed.lastIndexOf("@", typed.length - prefix.length - 1),
    kind: word === undefined ? null : (CATEGORIES[word] ?? null),
    prefix,
  };
}

/** What `@` could complete to now, panes first, as the host sent them. */
export function mentionMatches(
  slot: AssistantSlotView,
  typed: string,
): MentionItemView[] {
  const q = mentionQuery(typed);
  if (q === null) {
    return [];
  }
  return (slot.mentions ?? []).filter(
    (m) =>
      (q.kind === null || m.kind === q.kind) && m.insert.slice(1).startsWith(q.prefix),
  );
}

/** The longest start every string shares. */
function commonPrefix(all: string[]): string {
  let out = all[0] ?? "";
  for (const s of all) {
    while (!s.startsWith(out)) {
      out = out.slice(0, -1);
    }
  }
  return out;
}

/** Tab on a mention: the only match whole (a folder open for more, the
 *  rest closed by a space), or the start the matches share. `null` when
 *  nothing would change. */
export function completeMention(slot: AssistantSlotView, typed: string): string | null {
  const q = mentionQuery(typed);
  const matches = mentionMatches(slot, typed);
  if (q === null || matches.length === 0) {
    return null;
  }
  const head = typed.slice(0, q.at);
  const [only] = matches;
  if (matches.length === 1 && only !== undefined) {
    return head + only.insert + (only.kind === "dir" ? "" : " ");
  }
  const shared = commonPrefix(matches.map((m) => m.insert));
  return shared.length > typed.length - q.at && q.kind === null ? head + shared : null;
}

/** The picker under the prompt line, for what is typed now. A click on a
 *  usable skill completes its name, as Tab does; on a mention, the same. */
function paintPicker(composer: Composer, slot: AssistantSlotView): void {
  const mentions = mentionMatches(slot, composer.input.value)
    .slice(0, PICKER_ROWS)
    .map((m) => {
      const li = document.createElement("li");
      li.className = "assistant-skill";
      li.dataset["kind"] = m.kind;
      const name = document.createElement("span");
      name.className = "assistant-skill-name";
      name.textContent = m.label;
      li.append(name);
      li.addEventListener("mousedown", (e) => {
        e.preventDefault();
        const q = mentionQuery(composer.input.value);
        if (q !== null) {
          composer.input.value =
            composer.input.value.slice(0, q.at) +
            m.insert +
            (m.kind === "dir" ? "" : " ");
          paintPicker(composer, slot);
        }
      });
      return li;
    });
  if (mentions.length > 0) {
    composer.picker.replaceChildren(...mentions);
    composer.picker.hidden = false;
    return;
  }
  const items = skillMatches(slot, composer.input.value)
    .slice(0, PICKER_ROWS)
    .map((s) => {
      const li = document.createElement("li");
      li.className = "assistant-skill";
      const name = document.createElement("span");
      name.className = "assistant-skill-name";
      name.textContent = `/${s.name}`;
      const what = document.createElement("span");
      what.className = "assistant-skill-desc";
      what.textContent = usable(s) ? s.description : (s.broken ?? "");
      li.append(name, what);
      if (!usable(s)) {
        li.dataset["broken"] = "true";
        li.setAttribute("aria-disabled", "true");
        // Not a blur, and not a completion.
        li.addEventListener("mousedown", (e) => e.preventDefault());
        return li;
      }
      li.addEventListener("mousedown", (e) => {
        // Not a blur: the field keeps the caret.
        e.preventDefault();
        composer.input.value = `/${s.name} `;
        paintPicker(composer, slot);
      });
      return li;
    });
  composer.picker.replaceChildren(...items);
  composer.picker.hidden = items.length === 0;
}

/** The input takes the caret when the panel becomes active, and lets go of
 *  it when it stops being — the search panel's rule. */
function followTheKeyboard(dom: SlotDom, input: HTMLInputElement): void {
  const active = dom.root.dataset["role"] === "active";
  if (active === wasActive.get(dom)) {
    return;
  }
  wasActive.set(dom, active);
  // Activated by a press on the turns: focusing the field would move the
  // selection into it, and the text being dragged over would be lost.
  const selecting = pressedTurns.get(dom) === true;
  pressedTurns.delete(dom);
  if (active && !selecting && document.activeElement !== input) {
    input.focus();
  } else if (!active && document.activeElement === input) {
    input.blur();
  }
}

/** `<kbd>` for a key the hint names. */
function kbd(label: string): HTMLElement {
  const k = document.createElement("kbd");
  k.className = "assistant-key";
  k.textContent = label;
  return k;
}

/** A prompt mark: typographic, part of the console, hidden from readers. */
function promptMark(text: string): HTMLElement {
  const p = document.createElement("span");
  p.className = "assistant-prompt";
  p.setAttribute("aria-hidden", "true");
  p.textContent = text;
  return p;
}

type Answer = "once" | "always" | "no";

/** The answer a key gives a card: the terminal's 1/2/3, Enter and Esc —
 *  numbered with no gap (`norte_frontend::assistant::digit_answer`): 2 is
 *  no where there is no "always", and 3, the old habit, still is. */
function keyAnswer(key: string, offersAlways: boolean): Answer | null {
  // Never Enter: a yes must not be a key typed ahead (ADR 0200).
  if (key === "1") {
    return "once";
  }
  if (key === "2" && offersAlways) {
    return "always";
  }
  if (key === "Escape" || key === "2" || key === "3") {
    return "no";
  }
  return null;
}

/** Scripts whose code the reader unfolded, by card: a repaint keeps it. */
const unfolded = new WeakMap<SlotDom, string>();

/** Shows a folded script's code, and keeps it shown across repaints. */
function unfold(dom: SlotDom, code: string): void {
  unfolded.set(dom, code);
  const pre = dom.scroller.querySelector<HTMLElement>(
    ".assistant-ask .assistant-ask-command",
  );
  if (pre !== null) {
    pre.hidden = false;
  }
  dom.scroller.querySelector(".assistant-ask .assistant-ask-show")?.remove();
}

/** The run's question: what would leave, and the answers as buttons. */
function paintAsk(
  this: Screen,
  dom: SlotDom,
  slot: AssistantSlotView,
  ask: AssistantAskView,
): HTMLElement {
  const card = document.createElement("li");
  card.className = "assistant-ask";
  card.setAttribute("role", "alertdialog");
  const command = askedCode(ask);
  // A command reads as a sentence: why first, then the question, then
  // what it means (how isolated, who sees the output, where it writes).
  const [why, head, ...rest] = command !== "" ? ask.lines : ["", ...ask.lines];
  if ((why ?? "") !== "") {
    const w = document.createElement("div");
    w.className = "assistant-ask-why";
    w.textContent = why ?? "";
    card.append(w);
  }
  const title = document.createElement("div");
  title.className = "assistant-ask-title";
  title.id = `assistant-ask-${slot.slot_id}`;
  title.append(promptMark("?"), head ?? "");
  card.setAttribute("aria-labelledby", title.id);
  card.append(title);
  if (command !== "") {
    for (const line of rest.splice(0)) {
      const row = document.createElement("div");
      row.className = "assistant-ask-line";
      row.textContent = line;
      card.append(row);
    }
  }
  // Where it writes, a warning unless only new, undoable files come of it.
  const writes = ask.writes ?? "";
  if (writes !== "") {
    const w = document.createElement("div");
    w.className = "assistant-ask-writes";
    w.classList.toggle("warn", ask.writes_warn !== false);
    w.textContent = writes;
    card.append(w);
  }
  // The command, whole: a line is always in view; a script is folded under
  // its header (language, lines) until Space or a click unfolds it.
  if (command !== "") {
    const script = ask.script ?? "";
    const pre = document.createElement("pre");
    pre.className = "assistant-ask-command";
    if (script !== "") {
      const s = document.createElement("div");
      s.className = "assistant-ask-script";
      s.append(script, " ");
      const open = unfolded.get(dom) === command;
      pre.hidden = !open;
      if (!open) {
        const show = document.createElement("button");
        show.type = "button";
        show.className = "assistant-ask-show";
        show.textContent = this.t("assistant-card-show-script");
        show.addEventListener("click", () => unfold(dom, command));
        s.append(show);
      }
      card.append(s);
    }
    const code = document.createElement("code");
    const body = ask.body ?? [];
    if (body.length > 0) {
      // A script's line breaks are its structure, not a hazard to mark.
      body.forEach((row, k) => {
        code.append(...(k > 0 ? ["\n"] : []), ...markNonAscii(row));
      });
    } else {
      code.append(...markNonAscii(command));
    }
    pre.append(promptMark(script !== "" ? "▌" : "$"), code);
    card.append(pre);
  }
  // The file a line runs: its first lines, as text.
  const file = ask.file_text ?? [];
  if (file.length > 0) {
    const pre = document.createElement("pre");
    pre.className = "assistant-ask-file";
    pre.textContent = file.join("\n");
    card.append(pre);
  }
  for (const line of rest) {
    const row = document.createElement("div");
    row.className = "assistant-ask-line";
    row.textContent = line;
    card.append(row);
  }
  const always = command !== "" && (ask.always ?? "") !== "" ? (ask.always ?? "") : null;
  const labelled: [Answer, string][] = ask.cap
    ? [
        ["once", this.t("assistant-ask-continue")],
        ["no", this.t("assistant-ask-stop")],
      ]
    : [
        ["once", this.t(command !== "" ? "assistant-ask-run" : "assistant-ask-once")],
        ...(ask.offers_always
          ? [["always", always ?? this.t("assistant-ask-always")] as [Answer, string]]
          : []),
        ["no", this.t(command !== "" ? "assistant-ask-no-note" : "assistant-ask-no")],
      ];
  const bar = document.createElement("div");
  bar.className = "assistant-ask-answers";
  // Numbered with no gap, as `keyAnswer` reads them.
  for (const [i, [answer, label]] of labelled.entries()) {
    const k = String(i + 1);
    const b = document.createElement("button");
    b.type = "button";
    b.className = "assistant-ask-answer";
    b.dataset["answer"] = answer;
    b.append(kbd(k), " ", label);
    b.addEventListener("click", () => {
      if (answer === "no" && command !== "") {
        startNoting.call(this, dom);
        return;
      }
      this.send({ action: "assistant_answer", slot_id: slot.slot_id, answer });
    });
    bar.append(b);
  }
  card.append(bar);
  return card;
}

/** The note of a "no" to a command: Enter sends it, Esc a plain no; true
 *  once sent. Every other key is the note's. */
function noteKey(
  this: Screen,
  e: KeyboardEvent,
  field: HTMLInputElement,
  slot: number,
): boolean {
  if (e.key !== "Enter" && e.key !== "Escape") {
    return false;
  }
  e.preventDefault();
  e.stopPropagation();
  const note = e.key === "Enter" ? field.value.trim() : "";
  field.value = "";
  this.send(
    note === ""
      ? { action: "assistant_answer", slot_id: slot, answer: "no" }
      : { action: "assistant_answer", slot_id: slot, answer: "no", note },
  );
  return true;
}

function buildComposer(this: Screen, dom: SlotDom): Composer {
  dom.scroller.addEventListener(
    "mousedown",
    (e) => {
      const on = e.target instanceof Element ? e.target : null;
      pressedTurns.set(dom, on?.closest(".assistant-turns") != null);
    },
    true,
  );
  const root = document.createElement("div");
  root.className = "assistant-composer";
  const line = document.createElement("label");
  line.className = "assistant-line";
  const field = document.createElement("input");
  field.type = "text";
  field.className = "assistant-input";
  // Where typing goes while the panel has the keys (`render/focus.ts`).
  field.dataset["keyboardHome"] = "";
  field.spellcheck = false;
  field.autocomplete = "off";
  field.addEventListener("keydown", (e) => {
    const now = views.get(dom);
    if (now === undefined) {
      return;
    }
    // A question waiting takes the keys: Esc answers no, not cancel; a
    // digit answers only on an empty line, else it is typed; Enter is
    // swallowed. The host drops an answer to a card just painted.
    const ask = now.ask;
    if (ask) {
      if (noting.get(dom) === true && commandAsked(now)) {
        if (noteKey.call(this, e, field, now.slot_id)) {
          stopNoting(dom, field);
        }
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      const typing = field.value !== "" && e.key !== "Escape";
      // Space on an empty line unfolds a folded script.
      if (e.key === " " && !typing && (ask.script ?? "") !== "") {
        e.preventDefault();
        e.stopPropagation();
        unfold(dom, askedCode(ask));
        return;
      }
      const answer = typing ? null : keyAnswer(e.key, ask.offers_always);
      if (answer !== null) {
        e.preventDefault();
        e.stopPropagation();
        // A digit's no on a command asks why first; Esc stays a plain no.
        if (answer === "no" && e.key !== "Escape" && commandAsked(now)) {
          startNoting.call(this, dom);
          return;
        }
        this.send({ action: "assistant_answer", slot_id: now.slot_id, answer });
      }
      return;
    }
    // Esc while one of the run's commands runs stops the command; the run
    // goes on and hears it was stopped.
    if (e.key === "Escape" && now.running === true) {
      e.preventDefault();
      e.stopPropagation();
      this.send({ action: "assistant_stop_command", slot_id: now.slot_id });
      return;
    }
    // Esc while a turn is in flight cancels it; otherwise it goes on and
    // gives the keys back, as in the terminal.
    if (e.key === "Escape" && now.pending) {
      e.preventDefault();
      e.stopPropagation();
      this.send({ action: "assistant_cancel", slot_id: now.slot_id });
      return;
    }
    // Tab completes a `/name` or an `@mention` being typed; otherwise it
    // goes on to the host, where it moves to the next pane as from a
    // listing (`pane.switch`), and Shift+Tab goes back to the pane, as Esc.
    const name = keyName(e);
    if (name === "Tab" && (e.shiftKey || !completing(field.value))) {
      if (e.shiftKey) {
        e.preventDefault();
        e.stopPropagation();
        this.send(
          keyAction({
            key: "Escape",
            ctrl: false,
            alt: false,
            shift: false,
            meta: false,
          }),
        );
      }
      return;
    }
    // Enter, the arrows and Tab belong to the field: let through, an
    // empty Enter would open the entry under the LISTING's cursor.
    if (!["Enter", "ArrowUp", "ArrowDown", "Tab"].includes(name)) {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    // Tab completes the skill name when only one matches, and a mention as
    // far as its matches agree.
    if (name === "Tab") {
      const only = skillMatches(now, field.value).filter(usable);
      const mention = completeMention(now, field.value);
      if (only.length === 1 && only[0] !== undefined) {
        field.value = `/${only[0].name} `;
      } else if (mention !== null) {
        field.value = mention;
      }
      paintPicker(composer, now);
      return;
    }
    if (e.key !== "Enter" || now.pending) {
      return;
    }
    if (field.value.trim() === "") {
      // An empty Enter applies the newest order, or opens the newest
      // command in a terminal tab, as in the terminal; an order's usual
      // confirmation still asks.
      const index = lastActionable(now);
      if (index >= 0) {
        const turn = (now.first ?? 0) + index;
        this.send({ action: "assistant_apply", slot_id: now.slot_id, turn });
      }
      return;
    }
    sent.set(dom, { text: field.value, from: (now.first ?? 0) + now.turns.length });
    this.send({ action: "assistant_submit", slot_id: now.slot_id, text: field.value });
  });
  field.addEventListener("input", () => {
    const now = views.get(dom);
    if (now !== undefined) {
      paintPicker(composer, now);
    }
  });
  line.append(promptMark("›"), field);
  const picker = document.createElement("ul");
  picker.className = "assistant-skills";
  picker.hidden = true;
  const context = document.createElement("div");
  context.className = "assistant-context";
  const hint = document.createElement("div");
  hint.className = "assistant-hint";
  root.append(picker, context, mentionsGuide.call(this), line, hint);
  const composer: Composer = { root, input: field, picker, context, hint };
  return composer;
}

/** How to name panes and files with `@` (ADR 0204), folded until asked. */
function mentionsGuide(this: Screen): HTMLElement {
  const guide = document.createElement("details");
  guide.className = "assistant-guide";
  const summary = document.createElement("summary");
  summary.textContent = this.t("assistant-mentions-help-title");
  const list = document.createElement("ul");
  list.append(
    ...this.t("assistant-mentions-help")
      .split("\n")
      .map((l) => {
        const item = document.createElement("li");
        item.textContent = l;
        return item;
      }),
  );
  guide.append(summary, list);
  return guide;
}

/** The panes the next message works on, by number (ADR 0204): the active
 *  one marked, the ones out of reach dimmed and saying how to bring them. */
function paintContext(this: Screen, el: HTMLElement, slot: AssistantSlotView): void {
  const panes = slot.context ?? [];
  const shown = JSON.stringify(panes);
  if (el.dataset["shown"] === shown) {
    return;
  }
  el.dataset["shown"] = shown;
  el.setAttribute("aria-label", this.t("assistant-context-label"));
  el.hidden = panes.length === 0;
  el.replaceChildren(
    ...panes.map((p) => {
      const chip = document.createElement("span");
      chip.className = "assistant-context-pane";
      chip.dataset["reach"] = p.in_reach ? "in" : "out";
      chip.setAttribute("aria-current", String(p.active));
      chip.title = this.t(
        p.active
          ? "assistant-context-active"
          : p.in_reach
            ? "assistant-context-in"
            : "assistant-context-out",
      );
      const n = document.createElement("b");
      n.textContent = `@${String(p.n)}`;
      chip.append(n, ` ${p.display}`);
      return chip;
    }),
  );
}

/** `line` as text runs, each character outside printable ASCII in its own
 * marked span. */
function markNonAscii(line: string): (string | HTMLElement)[] {
  const out: (string | HTMLElement)[] = [];
  let plain = "";
  for (const c of line) {
    if (/^[\x20-\x7e]$/.test(c)) {
      plain += c;
      continue;
    }
    if (plain !== "") {
      out.push(plain);
      plain = "";
    }
    const mark = document.createElement("span");
    mark.className = "assistant-lookalike";
    mark.title = `U+${(c.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, "0")}`;
    mark.textContent = c;
    out.push(mark);
  }
  if (plain !== "") {
    out.push(plain);
  }
  return out;
}

/** The keys that apply right now, under the prompt line. */
function paintHint(this: Screen, hint: HTMLElement, slot: AssistantSlotView): void {
  const parts: (string | HTMLElement)[] = [];
  if (slot.pending && slot.running === true) {
    parts.push(kbd("Esc"), " ", this.t("assistant-hint-stop-command"));
  } else if (slot.pending) {
    parts.push(kbd("Esc"), " ", this.t("assistant-hint-cancel"));
  } else {
    parts.push(kbd("Enter"), " ", this.t("assistant-hint-send"));
    const newest = slot.turns[lastActionable(slot)];
    if (newest?.kind === "steps") {
      // Already translated by the host: "See the 3".
      parts.push("  ·  ", kbd("Enter"), " ", newest.found ?? "");
    } else if (newest !== undefined) {
      const what =
        newest.kind === "command" ? "assistant-hint-open" : "assistant-hint-apply";
      parts.push("  ·  ", kbd("Enter"), " ", this.t(what));
    }
  }
  hint.replaceChildren(...parts);
}

/** A run's table (bridge 131, ADR 0202): its summary folds and unfolds it;
 *  unfolded, a header and a row per file, every cell as text, a failed row
 *  marked, and the rows left out counted. */
function paintTable(
  this: Screen,
  item: HTMLElement,
  slot: AssistantSlotView,
  turn: AssistantTurnView,
  i: number,
): void {
  const number = (slot.first ?? 0) + i;
  const open = turn.unfolded === true;
  const toggle = document.createElement("button");
  toggle.type = "button";
  toggle.className = "assistant-table-toggle";
  toggle.setAttribute("aria-expanded", String(open));
  const label = document.createElement("span");
  label.className = "assistant-text";
  label.textContent = turn.text;
  toggle.append(promptMark(open ? "▾" : "▸"), label);
  toggle.addEventListener("click", () => {
    this.send({ action: "assistant_unfold", slot_id: slot.slot_id, turn: number });
  });
  item.append(toggle);
  if (!open) {
    return;
  }
  const wrap = document.createElement("div");
  wrap.className = "assistant-table-wrap";
  const table = document.createElement("table");
  table.className = "assistant-table";
  const head = document.createElement("tr");
  for (const c of turn.columns ?? []) {
    const th = document.createElement("th");
    th.scope = "col";
    th.textContent = c;
    head.append(th);
  }
  const thead = document.createElement("thead");
  thead.append(head);
  const body = document.createElement("tbody");
  (turn.cells ?? []).forEach((cells, r) => {
    const tr = document.createElement("tr");
    if (turn.failed?.[r] === true) {
      tr.dataset.failed = "";
    }
    for (const c of cells) {
      const td = document.createElement("td");
      td.textContent = c;
      tr.append(td);
    }
    body.append(tr);
  });
  table.append(thead, body);
  wrap.append(table);
  item.append(wrap);
  if (turn.note !== "") {
    const more = document.createElement("div");
    more.className = "assistant-note";
    more.textContent = turn.note;
    item.append(more);
  }
}

/** A run's steps (bridge 127): one line that folds and unfolds them, a row
 *  per step when unfolded, and "See the N" when its find counted files. */
function paintSteps(
  this: Screen,
  item: HTMLElement,
  slot: AssistantSlotView,
  turn: AssistantTurnView,
  i: number,
  newest: boolean,
): void {
  const number = (slot.first ?? 0) + i;
  const open = turn.unfolded === true;
  const toggle = document.createElement("button");
  toggle.type = "button";
  toggle.className = "assistant-steps";
  toggle.setAttribute("aria-expanded", String(open));
  const label = document.createElement("span");
  label.className = "assistant-text";
  label.textContent = turn.text;
  toggle.append(promptMark(open ? "▾" : "▸"), label);
  toggle.addEventListener("click", () => {
    this.send({ action: "assistant_unfold", slot_id: slot.slot_id, turn: number });
  });
  item.append(toggle);
  if (open) {
    const rows = document.createElement("ol");
    rows.className = "assistant-step-list";
    for (const row of turn.rows ?? []) {
      const li = document.createElement("li");
      li.className = "assistant-step-row";
      li.textContent = row;
      rows.append(li);
    }
    item.append(rows);
  }
  const found = turn.found ?? "";
  if (found !== "") {
    const see = document.createElement("button");
    see.type = "button";
    see.className = "assistant-found";
    if (newest) {
      see.append(kbd("↵"), " ");
    }
    see.append(found);
    see.addEventListener("click", () => {
      this.send({ action: "assistant_apply", slot_id: slot.slot_id, turn: number });
    });
    item.append(see);
  }
}

/** What a command brought in (bridge 132): the summary, and its Undo — the
 *  host asks with the timeline's count before undoing anything. */
function paintImported(
  this: Screen,
  item: HTMLElement,
  slot: AssistantSlotView,
  turn: AssistantTurnView,
  i: number,
  newest: boolean,
): void {
  const row = document.createElement("div");
  row.className = "assistant-imported";
  const text = document.createElement("span");
  text.className = "assistant-text";
  text.textContent = turn.text;
  row.append(promptMark("⇣"), text);
  const label = turn.undo ?? "";
  if (label !== "") {
    const undo = document.createElement("button");
    undo.type = "button";
    undo.className = "assistant-apply";
    if (newest) {
      undo.append(kbd("↵"), " ");
    }
    undo.append(label);
    undo.addEventListener("click", () => {
      const turn = (slot.first ?? 0) + i;
      this.send({ action: "assistant_apply", slot_id: slot.slot_id, turn });
    });
    row.append(undo);
  }
  item.append(row);
}

export function paintAssistant(
  this: Screen,
  dom: SlotDom,
  slot: AssistantSlotView,
): void {
  dom.root.setAttribute("aria-label", this.t("assistant-title"));
  dom.scroller.className = "assistant";
  dom.title.replaceChildren(document.createTextNode(this.t("assistant-title")));

  const list = document.createElement("ol");
  list.className = "assistant-turns";
  list.setAttribute("aria-live", "polite");
  if (slot.turns.length === 0 && !slot.pending) {
    const empty = document.createElement("li");
    empty.className = "assistant-empty";
    empty.append(promptMark("›"));
    const text = document.createElement("span");
    text.textContent = slot.empty;
    empty.append(text);
    list.append(empty);
  }
  const newestActionable = lastActionable(slot);
  slot.turns.forEach((turn, i) => {
    const item = document.createElement("li");
    item.className = "assistant-turn";
    item.dataset["kind"] = turn.kind;
    const text = document.createElement("div");
    text.className = "assistant-text";
    text.textContent = turn.text;
    if (turn.kind === "reader") {
      item.append(promptMark("›"), text);
    } else if (turn.kind === "order") {
      const block = document.createElement("div");
      block.className = "assistant-command";
      const apply = document.createElement("button");
      apply.type = "button";
      apply.className = "assistant-apply";
      if (i === newestActionable) {
        apply.append(kbd("↵"), " ");
      }
      apply.append(this.t("assistant-apply"));
      apply.addEventListener("click", () => {
        // The turn's number, which the cap dropping older turns does not
        // shift.
        const turn = (slot.first ?? 0) + i;
        this.send({ action: "assistant_apply", slot_id: slot.slot_id, turn });
      });
      block.append(promptMark(":"), text, apply);
      item.append(block);
    } else if (turn.kind === "command") {
      // A system command: the reader runs it, in a NEW terminal tab where
      // it arrives typed and not submitted, or copies it.
      const block = document.createElement("div");
      block.className = "assistant-command assistant-system";
      const shell = document.createElement("span");
      shell.className = "assistant-shell";
      shell.textContent = turn.shell;
      const open = document.createElement("button");
      open.type = "button";
      open.className = "assistant-apply";
      if (i === newestActionable) {
        open.append(kbd("↵"), " ");
      }
      open.append(this.t("assistant-open-terminal"));
      open.addEventListener("click", () => {
        const turn = (slot.first ?? 0) + i;
        this.send({ action: "assistant_apply", slot_id: slot.slot_id, turn });
      });
      const copy = document.createElement("button");
      copy.type = "button";
      copy.className = "assistant-copy";
      copy.textContent = this.t("assistant-copy");
      // Through the host's clipboard, which says whether a helper took it.
      copy.addEventListener("click", () => {
        const turn = (slot.first ?? 0) + i;
        this.send({ action: "assistant_copy", slot_id: slot.slot_id, turn });
      });
      text.replaceChildren(...markNonAscii(turn.text));
      text.classList.add("assistant-command-text");
      block.append(promptMark("$"), text, shell, open, copy);
      item.append(block);
      // A Cyrillic `і` in a domain looks like the Latin one; the vet lets
      // non-ASCII through (a path may be `~/Música`), so it is said here.
      if (!/^[\x20-\x7e]*$/.test(turn.text)) {
        const warn = document.createElement("div");
        warn.className = "assistant-non-ascii";
        warn.textContent = this.t("assistant-command-non-ascii");
        item.append(warn);
      }
    } else if (turn.kind === "steps") {
      paintSteps.call(this, item, slot, turn, i, i === newestActionable);
    } else if (turn.kind === "table") {
      // Its note ("… 5 more") belongs to the unfolded rows: painted there.
      paintTable.call(this, item, slot, turn, i);
    } else if (turn.kind === "imported") {
      paintImported.call(this, item, slot, turn, i, i === newestActionable);
    } else {
      item.append(text);
    }
    if (turn.note !== "" && turn.kind !== "table") {
      const note = document.createElement("div");
      note.className = "assistant-note";
      note.textContent = turn.note;
      item.append(note);
    }
    if (turn.written_for !== "") {
      const w = document.createElement("div");
      w.className = "assistant-written-for";
      w.textContent = turn.written_for;
      item.append(w);
    }
    list.append(item);
  });
  if (slot.pending) {
    // What the run has done so far, one row per step, above the cursor.
    for (const row of slot.live ?? []) {
      const live = document.createElement("li");
      live.className = "assistant-live-row";
      live.textContent = row;
      list.append(live);
    }
  }
  if (slot.pending && slot.running === true) {
    // The command running: its last lines, as they come, and the way to
    // stop it — which stops the command, not the run.
    const tail = document.createElement("li");
    tail.className = "assistant-tail";
    for (const l of slot.tail ?? []) {
      const row = document.createElement("div");
      row.className = "assistant-tail-line";
      row.textContent = l;
      tail.append(row);
    }
    const stop = document.createElement("button");
    stop.type = "button";
    stop.className = "assistant-stop-command";
    stop.textContent = this.t("assistant-stop-command");
    stop.addEventListener("click", () => {
      this.send({ action: "assistant_stop_command", slot_id: slot.slot_id });
    });
    tail.append(stop);
    list.append(tail);
  }
  if (slot.ask) {
    list.append(paintAsk.call(this, dom, slot, slot.ask));
  } else if (slot.pending) {
    const thinking = document.createElement("li");
    thinking.className = "assistant-thinking";
    const cursor = document.createElement("span");
    cursor.className = "assistant-cursor";
    cursor.setAttribute("aria-hidden", "true");
    const label = document.createElement("span");
    label.textContent = this.t("assistant-thinking");
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "assistant-cancel";
    cancel.textContent = this.t("assistant-cancel");
    cancel.addEventListener("click", () => {
      this.send({ action: "assistant_cancel", slot_id: slot.slot_id });
    });
    thinking.append(cursor, label, cancel);
    list.append(thinking);
  }

  views.set(dom, slot);
  let composer = composers.get(dom);
  if (composer === undefined) {
    composer = buildComposer.call(this, dom);
    composers.set(dom, composer);
  }
  const input = composer.input;
  // Until the host took what was sent (`taken`) the text stays, so a
  // refused send loses nothing.
  const pendingSend = sent.get(dom);
  if (pendingSend !== undefined && taken(slot, pendingSend.text, pendingSend.from)) {
    if (input.value === pendingSend.text) {
      input.value = "";
    }
    sent.delete(dom);
  }
  // Read-only, not disabled, while a turn is in flight: a disabled field
  // drops the caret and hears no Esc.
  // Except for the note of a "no" to a command, while that card is up.
  if (!commandAsked(slot)) {
    stopNoting(dom, input);
  }
  const explaining = noting.get(dom) === true;
  input.readOnly = slot.pending && !explaining;
  const prompt = this.t(explaining ? "assistant-note-prompt" : "assistant-placeholder");
  input.placeholder = prompt;
  input.setAttribute("aria-label", prompt);
  composer.root.dataset["pending"] = String(slot.pending);
  paintHint.call(this, composer.hint, slot);
  paintContext.call(this, composer.context, slot);
  // The skills may arrive after the `/` was typed.
  paintPicker(composer, slot);
  // Only the list is replaced: taking the field out of the DOM, even to put
  // it back, drops its focus and the caret in the middle of a word. And
  // only when what it shows changed: any update repainted it, and a
  // replaced list drops the reader's selection.
  const shown = JSON.stringify([
    slot.turns,
    slot.pending,
    slot.live,
    slot.empty,
    slot.first,
    slot.ask,
    slot.running,
    slot.tail,
    this.t("assistant-thinking"),
  ]);
  const old = dom.scroller.querySelector(":scope > .assistant-turns");
  if (composer.root.parentElement === dom.scroller && old !== null) {
    if (painted.get(dom) !== shown) {
      old.replaceWith(list);
      list.lastElementChild?.scrollIntoView({ block: "end" });
    }
  } else {
    dom.scroller.replaceChildren(list, composer.root);
    list.lastElementChild?.scrollIntoView({ block: "end" });
  }
  painted.set(dom, shown);
  followTheKeyboard(dom, input);
}
