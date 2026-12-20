// The assistant panel's painter (bridge 116, ADR 0186). The host sends the
// turns already sanitized; this paints them with `textContent` only — model
// text is never HTML — and keeps its own composer across repaints, so a turn
// landing while the reader types does not steal the caret.
//
// It reads as a console: the reader's lines behind a prompt, the model's
// answers indented under them, an order as a command block with its own
// Apply, and the composer docked at the foot like a shell's prompt line.

import type { Screen } from "../render";
import type { AssistantSlotView } from "../types";
import type { SlotDom } from "./dom";

/** The docked prompt line: its field, the hint under it. */
interface Composer {
  root: HTMLElement;
  input: HTMLInputElement;
  hint: HTMLElement;
}

const composers = new WeakMap<SlotDom, Composer>();
const wasActive = new WeakMap<SlotDom, boolean>();
/** The latest view of each panel: the field's handlers outlive the paint
 *  that created them. */
const views = new WeakMap<SlotDom, AssistantSlotView>();
/** What the field sent: it is emptied only once the host took it — a
 *  refused send keeps the text. */
const sent = new WeakMap<SlotDom, string>();
/** What the turn list on screen was painted from: an identical view keeps
 *  the list, and with it whatever the reader is selecting. */
const painted = new WeakMap<SlotDom, string>();
/** The last press on the panel landed on the turns: the reader is
 *  selecting, and the field must not take the focus (and the selection). */
const pressedTurns = new WeakMap<SlotDom, boolean>();

/** The index of the newest turn Apply acts on (an order or a system
 *  command), or -1. */
export function lastActionable(slot: AssistantSlotView): number {
  for (let i = slot.turns.length - 1; i >= 0; i--) {
    const kind = slot.turns[i]?.kind;
    if (kind === "order" || kind === "command") {
      return i;
    }
  }
  return -1;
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
  field.spellcheck = false;
  field.autocomplete = "off";
  field.addEventListener("keydown", (e) => {
    const now = views.get(dom);
    if (now === undefined) {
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
    // Enter, the arrows and Tab belong to the field: let through, an
    // empty Enter would open the entry under the LISTING's cursor.
    if (!["Enter", "ArrowUp", "ArrowDown", "Tab"].includes(e.key)) {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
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
    sent.set(dom, field.value);
    this.send({ action: "assistant_submit", slot_id: now.slot_id, text: field.value });
  });
  line.append(promptMark("›"), field);
  const hint = document.createElement("div");
  hint.className = "assistant-hint";
  root.append(line, hint);
  return { root, input: field, hint };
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
  if (slot.pending) {
    parts.push(kbd("Esc"), " ", this.t("assistant-hint-cancel"));
  } else {
    parts.push(kbd("Enter"), " ", this.t("assistant-hint-send"));
    const newest = slot.turns[lastActionable(slot)];
    if (newest !== undefined) {
      const what =
        newest.kind === "command" ? "assistant-hint-open" : "assistant-hint-apply";
      parts.push("  ·  ", kbd("Enter"), " ", this.t(what));
    }
  }
  hint.replaceChildren(...parts);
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
    } else {
      item.append(text);
    }
    if (turn.note !== "") {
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
  // The host took what was sent once a paint shows a turn in flight (the
  // field cannot send while one is): until then the text stays, so a
  // refused send loses nothing. Not by counting turns — at the cap the
  // count stays put while the oldest drops.
  const pendingSend = sent.get(dom);
  if (pendingSend !== undefined && slot.pending) {
    if (input.value === pendingSend) {
      input.value = "";
    }
    sent.delete(dom);
  }
  // Read-only, not disabled, while a turn is in flight: a disabled field
  // drops the caret and hears no Esc.
  input.readOnly = slot.pending;
  input.placeholder = this.t("assistant-placeholder");
  input.setAttribute("aria-label", this.t("assistant-placeholder"));
  composer.root.dataset["pending"] = String(slot.pending);
  paintHint.call(this, composer.hint, slot);
  // Only the list is replaced: taking the field out of the DOM, even to put
  // it back, drops its focus and the caret in the middle of a word. And
  // only when what it shows changed: any update repainted it, and a
  // replaced list drops the reader's selection.
  const shown = JSON.stringify([
    slot.turns,
    slot.pending,
    slot.empty,
    slot.first,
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
