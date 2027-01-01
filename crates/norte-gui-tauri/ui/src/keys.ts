// From the browser's event to the keymap's vocabulary. And nothing else.
//
// Who resolves the key — a half-finished prefix, a counter, which command
// `ctrl+shift+f5` is bound to — is Rust, with the same resolver and the same
// presets as the TUI (decision D14). Only the event's SHAPE is translated
// here.

import type { KeyInput, UiAction } from "./types";

/** Keys that are not a key on their own: they only modify the next one. */
const MODIFIER_ONLY = new Set(["Shift", "Control", "Alt", "Meta", "AltGraph", "Dead"]);

/** The event's key name. WebKitGTK names Shift+Tab (X's `ISO_Left_Tab`)
 *  "Unidentified", and Shift+Tab then reached nothing; its code is still
 *  the Tab key's. */
export function keyName(e: KeyboardEvent): string {
  // `keyCode` is deprecated and still the one field WebKitGTK fills for it.
  if (e.key === "Unidentified" && (e.code === "Tab" || e.keyCode === 9)) {
    return "Tab";
  }
  return e.key;
}

/** `null` if the event is not a key the host should see. */
export function keyInputOf(e: KeyboardEvent): KeyInput | null {
  if (e.isComposing) {
    // Mid-IME composition: the text does not exist yet.
    return null;
  }
  if (MODIFIER_ONLY.has(e.key)) {
    return null;
  }
  return {
    key: keyName(e),
    ctrl: e.ctrlKey,
    alt: e.altKey,
    shift: e.shiftKey,
    meta: e.metaKey,
  };
}

/** Keys that EDIT a text field without typing a character. */
const EDITING = new Set([
  "Backspace",
  "Delete",
  "ArrowLeft",
  "ArrowRight",
  "Home",
  "End",
]);

/**
 * A character typed into the first-run welcome's API key field, or `null`.
 *
 * It goes out as `wizard_type { secret }`, not as a plain `key`: the
 * window's trace redacts a secret by name and records keys as they are, so
 * a key typed letter by letter used to be rebuildable from the trace. A
 * dialog on top owns the keys instead (its `y` is an answer, not a letter).
 */
export function welcomeSecretOf(
  k: KeyInput,
  fieldFocused: boolean,
  dialogUp: boolean,
): string | null {
  if (!fieldFocused || dialogUp || k.ctrl || k.alt || k.meta) {
    return null;
  }
  return [...k.key].length === 1 ? k.key : null;
}

/**
 * Is this key the focused text FIELD's, and not the host's?
 *
 * An open field owns the text keys and the editing keys. It already owned
 * the text ones; it did not own the editing ones, and that missing half made
 * `preventDefault` cancel the field's own delete and paste — and the host
 * swallowed them without doing anything. So a half-typed name could not be
 * corrected and nothing could be pasted into it.
 *
 * It barely showed with an `mkdir` — you just retype it — and stops being a
 * minor annoyance in a PASSWORD field (#327): forty random characters,
 * without seeing what is typed, and the only way out of a typo was Escape,
 * which abandons navigation. The TUI has always had both, and its comment
 * says why pasting matters here more than anywhere: pasting from a password
 * manager is how most people answer that dialog.
 *
 * Lives here, exported, and not inside `main.ts`'s handler, because there
 * was no way to test it there — and it was not tested.
 */
export function isForTheField(k: KeyInput, hasField: boolean): boolean {
  if (!hasField) {
    return false;
  }
  // "A text key" is measured in code points, not UTF-16 units: `length === 1`
  // leaves out an emoji (two units) and an NFD `é` (macOS), so
  // `preventDefault` used to take them and they could not be typed.
  const isText = !k.ctrl && !k.alt && !k.meta && [...k.key].length === 1;
  // The field's clipboard and undo. `meta` left out on purpose: on this
  // desktop it is not an editing modifier, and letting it through would open
  // a gap host chords could slip through.
  const isClipboard = k.ctrl && !k.alt && !k.meta && "vacxz".includes(k.key);
  return isText || EDITING.has(k.key) || isClipboard;
}

/**
 * Is this the clipboard's paste chord, pressed with the search box open?
 *
 * The box has no `<input>` of its own, so [`isForTheField`] never keeps its
 * keys — and `preventDefault` on the chord cancels the paste itself: the
 * `paste` event the box listens for (`paintGoto`) never fired and the host
 * got a bare `ctrl+v` it ignores. So the chord is let through, unsent, and
 * the text arrives by the `paste` event. Ctrl+V and Shift+Insert, and Cmd+V
 * where Cmd is the clipboard's modifier.
 */
export function isPasteIntoTheBox(k: KeyInput, boxOpen: boolean): boolean {
  if (!boxOpen) {
    return false;
  }
  const v = k.key === "v" || k.key === "V";
  const ctrlV = k.ctrl && !k.alt && !k.meta && !k.shift && v;
  const cmdV = k.meta && !k.ctrl && !k.alt && !k.shift && v;
  const shiftInsert = k.shift && !k.ctrl && !k.alt && !k.meta && k.key === "Insert";
  return ctrlV || cmdV || shiftInsert;
}

/**
 * Is this a terminal's paste chord, pressed with the terminal panel holding
 * the keyboard? Let through unsent, as for the box: the text comes by the
 * `paste` event (`terminal_paste`). Ctrl+Shift+V, Shift+Insert and Cmd+V —
 * never a bare Ctrl+V, which a shell reads as "insert the next key as is".
 */
export function isPasteIntoTheTerminal(k: KeyInput, terminalHasKeys: boolean): boolean {
  if (!terminalHasKeys || k.alt) {
    return false;
  }
  const v = k.key === "v" || k.key === "V";
  const ctrlShiftV = k.ctrl && k.shift && !k.meta && v;
  const cmdV = k.meta && !k.ctrl && !k.shift && v;
  const shiftInsert = k.shift && !k.ctrl && !k.meta && k.key === "Insert";
  return ctrlShiftV || cmdV || shiftInsert;
}

/**
 * Is this the clipboard's copy chord, pressed with text selected on the
 * page (the assistant's conversation, a viewer)?
 *
 * Then the selection is copied through the host (`copy_text`): WebKitGTK's
 * own copy fires only on Ctrl+C, so the terminal habit Ctrl+Shift+C copied
 * nothing. Ctrl+C (with or without Shift), Ctrl+Insert and Cmd+C — but with
 * the terminal holding the keys a bare Ctrl+C is the shell's interrupt, even
 * with a selection left elsewhere.
 */
export function isCopyOfSelection(
  k: KeyInput,
  hasSelection: boolean,
  terminalHasKeys = false,
): boolean {
  if (!hasSelection || k.alt) {
    return false;
  }
  const c = k.key === "c" || k.key === "C";
  const ctrlC = k.ctrl && !k.meta && c && (k.shift || !terminalHasKeys);
  const cmdC = k.meta && !k.ctrl && !k.shift && c;
  const ctrlInsert = k.ctrl && !k.meta && !k.shift && k.key === "Insert";
  return ctrlC || cmdC || ctrlInsert;
}

/**
 * Does letting go of the mouse copy this selection (`[ui] copy_on_select`)?
 * Only text selected in the assistant or the terminal panel, the two that
 * read as a terminal: a listing's rows are not selected as text.
 */
export function copiesOnSelect(
  enabled: boolean,
  text: string,
  anchor: Node | null,
): boolean {
  if (!enabled || text === "" || anchor === null) {
    return false;
  }
  const el = anchor instanceof Element ? anchor : anchor.parentElement;
  const kind = el?.closest<HTMLElement>("[data-kind]")?.dataset["kind"];
  return kind === "assistant" || kind === "terminal";
}

export function keyAction(k: KeyInput): UiAction {
  return { action: "key", ...k };
}

/** The minimal shape of a keyboard event [`AltSolo`] looks at. */
export interface RawKey {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/**
 * Alt pressed and released ALONE: the desktop gesture for going to the menu
 * bar (bridge 68).
 *
 * It arms when Alt goes down with no other modifier and disarms with
 * ANYTHING else in between — another key, a click, losing focus — so
 * `Alt+F4`, `Alt+Tab` or dragging with Alt do not open the menu on release.
 * `AltGraph` is not Alt: on a Spanish keyboard it types `@` and `#`, and
 * opening the menu there would break half of what gets typed.
 *
 * It only detects. What happens next — collapse, open, nothing if there is a
 * dialog — is decided by the host.
 */
export class AltSolo {
  private armed = false;

  /** A `keydown`. Alt's held-down repeat does not disarm it. */
  down(e: RawKey): void {
    this.armed = e.key === "Alt" && !e.ctrlKey && !e.shiftKey && !e.metaKey;
  }

  /** A `keyup`: `true` if it closes an Alt-alone. */
  up(e: RawKey): boolean {
    const was = this.armed && e.key === "Alt";
    this.armed = false;
    return was;
  }

  /** Something that is not the keyboard got in the way (click, wheel, focus). */
  release(): void {
    this.armed = false;
  }
}
