import { describe, expect, it } from "vitest";

import {
  AltSolo,
  copiesOnSelect,
  isCopyOfSelection,
  isForTheField,
  isPasteIntoTheBox,
  isPasteIntoTheTerminal,
  keyInputOf,
  welcomeSecretOf,
} from "../src/keys";

describe("the welcome's key field", () => {
  const k = (
    key: string,
    mods: Partial<Record<"ctrl" | "alt" | "meta" | "shift", boolean>> = {},
  ) => ({
    key,
    ctrl: false,
    alt: false,
    meta: false,
    shift: false,
    ...mods,
  });

  it("sends a typed character as the secret it is, never as a plain key", () => {
    expect(welcomeSecretOf(k("s"), true, false)).toBe("s");
    expect(welcomeSecretOf(k("K", { shift: true }), true, false)).toBe("K");
  });

  it("leaves everything else alone", () => {
    expect(welcomeSecretOf(k("s"), false, false), "field not focused").toBeNull();
    expect(welcomeSecretOf(k("y"), true, true), "a dialog is up: its key").toBeNull();
    expect(welcomeSecretOf(k("Backspace"), true, false)).toBeNull();
    expect(welcomeSecretOf(k("c", { ctrl: true }), true, false)).toBeNull();
  });
});

describe("Shift+Tab", () => {
  it("is Tab with shift, though WebKitGTK names it Unidentified", () => {
    const e = new KeyboardEvent("keydown", {
      key: "Unidentified",
      code: "Tab",
      shiftKey: true,
    });
    expect(keyInputOf(e)).toMatchObject({ key: "Tab", shift: true });
    const other = new KeyboardEvent("keydown", { key: "Unidentified", code: "KeyQ" });
    expect(keyInputOf(other)?.key).toBe("Unidentified");
  });
});

describe("copying selected text", () => {
  const k = (
    key: string,
    mods: Partial<Record<"ctrl" | "alt" | "meta" | "shift", boolean>> = {},
  ) => ({
    key,
    ctrl: mods.ctrl ?? false,
    alt: mods.alt ?? false,
    shift: mods.shift ?? false,
    meta: mods.meta ?? false,
  });

  it("lets the copy chords through while text is selected", () => {
    // Every key outside a field went to the host with `preventDefault`, so
    // text selected in the assistant could never be copied.
    expect(isCopyOfSelection(k("c", { ctrl: true }), true)).toBe(true);
    expect(isCopyOfSelection(k("C", { ctrl: true, shift: true }), true)).toBe(true);
    expect(isCopyOfSelection(k("Insert", { ctrl: true }), true)).toBe(true);
    expect(isCopyOfSelection(k("c", { meta: true }), true)).toBe(true);
  });

  it("with nothing selected, or another chord, the key is the host's", () => {
    expect(isCopyOfSelection(k("c", { ctrl: true }), false)).toBe(false);
    expect(isCopyOfSelection(k("c"), true)).toBe(false);
    expect(isCopyOfSelection(k("c", { ctrl: true, alt: true }), true)).toBe(false);
    expect(isCopyOfSelection(k("v", { ctrl: true }), true)).toBe(false);
  });

  it("with the terminal holding the keys, bare Ctrl+C is the shell's", () => {
    // A selection left in the assistant must not turn the shell's interrupt
    // into a copy; the terminal's copy is Ctrl+Shift+C or Ctrl+Insert.
    expect(isCopyOfSelection(k("c", { ctrl: true }), true, true)).toBe(false);
    expect(isCopyOfSelection(k("C", { ctrl: true, shift: true }), true, true)).toBe(true);
    expect(isCopyOfSelection(k("Insert", { ctrl: true }), true, true)).toBe(true);
  });
});

describe("copy on select", () => {
  const inPanel = (kind: string): Node => {
    const slot = document.createElement("div");
    slot.dataset["kind"] = kind;
    const text = document.createTextNode("hola");
    slot.append(text);
    return text;
  };

  it("copies a selection made in the assistant or the terminal panel", () => {
    expect(copiesOnSelect(true, "hola", inPanel("assistant"))).toBe(true);
    expect(copiesOnSelect(true, "hola", inPanel("terminal"))).toBe(true);
  });

  it("but not in a listing, not empty, and not when it is off", () => {
    expect(copiesOnSelect(true, "hola", inPanel("browser"))).toBe(false);
    expect(copiesOnSelect(true, "", inPanel("assistant"))).toBe(false);
    expect(copiesOnSelect(false, "hola", inPanel("assistant"))).toBe(false);
    expect(copiesOnSelect(true, "hola", null)).toBe(false);
  });
});

function ev(init: KeyboardEventInit): KeyboardEvent {
  return new KeyboardEvent("keydown", init);
}

describe("keys", () => {
  it("travel with the browser's name and its modifiers", () => {
    expect(keyInputOf(ev({ key: "ArrowDown" }))).toEqual({
      key: "ArrowDown",
      ctrl: false,
      alt: false,
      shift: false,
      meta: false,
    });
    expect(keyInputOf(ev({ key: "F5", ctrlKey: true, shiftKey: true }))?.ctrl).toBe(true);
  });

  it("a modifier ALONE is not a key", () => {
    for (const key of ["Shift", "Control", "Alt", "Meta"]) {
      expect(keyInputOf(ev({ key }))).toBeNull();
    }
  });

  it("mid-IME-composition sends nothing", () => {
    expect(keyInputOf(ev({ key: "a", isComposing: true }))).toBeNull();
  });

  it("resolves NOTHING: sends the key, not the command", () => {
    // If this stopped being true there would be two keymaps (decision D14).
    const k = keyInputOf(ev({ key: "q", ctrlKey: true }));
    expect(k).toEqual({ key: "q", ctrl: true, alt: false, shift: false, meta: false });
  });
});

describe("a TEXT key", () => {
  it("is measured in code points, not UTF-16 units", () => {
    // An emoji is two UTF-16 units and ONE code point: measured with
    // `length`, the text field wouldn't receive it and it couldn't be typed
    // into a name.
    const emoji = keyInputOf(ev({ key: "😀" }));
    expect(emoji).not.toBeNull();
    expect([...(emoji?.key ?? "")].length).toBe(1);
    expect((emoji?.key ?? "").length).toBe(2);
  });

  it("an é in NFD is TWO code points: it's not a text key", () => {
    const nfd = keyInputOf(ev({ key: "e\u{301}" }));
    expect(nfd).not.toBeNull();
    expect([...(nfd?.key ?? "")].length).toBe(2);
  });
});

describe("an open text field", () => {
  const k = (
    key: string,
    mods: Partial<Record<"ctrl" | "alt" | "meta" | "shift", boolean>> = {},
  ) => ({
    key,
    ctrl: mods.ctrl ?? false,
    alt: mods.alt ?? false,
    shift: mods.shift ?? false,
    meta: mods.meta ?? false,
  });

  it("keeps the keys that TYPE", () => {
    expect(isForTheField(k("a"), true)).toBe(true);
    expect(isForTheField(k("\u{1F600}"), true)).toBe(true);
  });

  it("and the ones that EDIT, which is the missing half", () => {
    // Without this, `preventDefault` cancelled the field's own deletion and
    // the host swallowed it: a half-typed name couldn't be corrected, and in
    // a password field (#327) — forty characters, without seeing them — the
    // only way out of a typo was abandoning navigation.
    for (const key of ["Backspace", "Delete", "ArrowLeft", "ArrowRight", "Home", "End"]) {
      expect(isForTheField(k(key), true)).toBe(true);
    }
  });

  it("and paste, which is how a password dialog gets answered", () => {
    expect(isForTheField(k("v", { ctrl: true }), true)).toBe(true);
    expect(isForTheField(k("c", { ctrl: true }), true)).toBe(true);
    expect(isForTheField(k("z", { ctrl: true }), true)).toBe(true);
  });

  it("but NOT the host's chords", () => {
    // `ctrl+q` is not editing: if the field kept it, there would be no way
    // to leave the window with a dialog in front.
    expect(isForTheField(k("q", { ctrl: true }), true)).toBe(false);
    expect(isForTheField(k("Enter"), true)).toBe(false);
    expect(isForTheField(k("Escape"), true)).toBe(false);
    expect(isForTheField(k("F5"), true)).toBe(false);
    expect(isForTheField(k("Tab"), true)).toBe(false);
  });

  it("and with no field open, nothing is kept", () => {
    expect(isForTheField(k("a"), false)).toBe(false);
    expect(isForTheField(k("Backspace"), false)).toBe(false);
  });
});

describe("the open search box", () => {
  const k = (
    key: string,
    mods: Partial<Record<"ctrl" | "alt" | "meta" | "shift", boolean>> = {},
  ) => ({
    key,
    ctrl: mods.ctrl ?? false,
    alt: mods.alt ?? false,
    shift: mods.shift ?? false,
    meta: mods.meta ?? false,
  });

  it("lets the paste chords through, so the native paste fires", () => {
    // The box has no `<input>`: cancelling the chord cancelled the paste, and
    // the `paste` event the box listens for never came.
    expect(isPasteIntoTheBox(k("v", { ctrl: true }), true)).toBe(true);
    expect(isPasteIntoTheBox(k("Insert", { shift: true }), true)).toBe(true);
    expect(isPasteIntoTheBox(k("v", { meta: true }), true)).toBe(true);
  });

  it("but every other key is still the host's", () => {
    expect(isPasteIntoTheBox(k("a"), true)).toBe(false);
    expect(isPasteIntoTheBox(k("Enter"), true)).toBe(false);
    expect(isPasteIntoTheBox(k("c", { ctrl: true }), true)).toBe(false);
    expect(isPasteIntoTheBox(k("v", { ctrl: true, alt: true }), true)).toBe(false);
    expect(isPasteIntoTheBox(k("v", { ctrl: true, shift: true }), true)).toBe(false);
    expect(isPasteIntoTheBox(k("Insert"), true)).toBe(false);
  });

  it("and with the box closed, a paste chord is a key like any other", () => {
    expect(isPasteIntoTheBox(k("v", { ctrl: true }), false)).toBe(false);
    expect(isPasteIntoTheBox(k("Insert", { shift: true }), false)).toBe(false);
  });
});

describe("pasting into the terminal panel", () => {
  const k = (
    key: string,
    mods: Partial<Record<"ctrl" | "alt" | "meta" | "shift", boolean>> = {},
  ) => ({
    key,
    ctrl: mods.ctrl ?? false,
    alt: mods.alt ?? false,
    shift: mods.shift ?? false,
    meta: mods.meta ?? false,
  });

  it("lets a terminal's paste chords through, so the native paste fires", () => {
    expect(isPasteIntoTheTerminal(k("V", { ctrl: true, shift: true }), true)).toBe(true);
    expect(isPasteIntoTheTerminal(k("Insert", { shift: true }), true)).toBe(true);
    expect(isPasteIntoTheTerminal(k("v", { meta: true }), true)).toBe(true);
  });

  it("but Ctrl+V is the shell's (insert the next key literally)", () => {
    expect(isPasteIntoTheTerminal(k("v", { ctrl: true }), true)).toBe(false);
    expect(isPasteIntoTheTerminal(k("a"), true)).toBe(false);
  });

  it("and without the terminal holding the keys, they are keys", () => {
    expect(isPasteIntoTheTerminal(k("V", { ctrl: true, shift: true }), false)).toBe(
      false,
    );
    expect(isPasteIntoTheTerminal(k("Insert", { shift: true }), false)).toBe(false);
  });
});

describe("Alt ALONE (bridge 68)", () => {
  const t = (
    key: string,
    mods: Partial<{ ctrlKey: boolean; shiftKey: boolean; metaKey: boolean }> = {},
  ) => ({
    key,
    ctrlKey: false,
    shiftKey: false,
    metaKey: false,
    ...mods,
  });

  it("pressing and releasing Alt with nothing in between is the gesture", () => {
    const a = new AltSolo();
    a.down(t("Alt"));
    expect(a.up(t("Alt"))).toBe(true);
  });

  it("Alt held and repeating is still the gesture", () => {
    const a = new AltSolo();
    a.down(t("Alt"));
    a.down(t("Alt"));
    expect(a.up(t("Alt"))).toBe(true);
  });

  it("Alt+another key is NOT it, even if Alt is released last", () => {
    const a = new AltSolo();
    a.down(t("Alt"));
    a.down(t("F4"));
    expect(a.up(t("F4"))).toBe(false);
    expect(a.up(t("Alt"))).toBe(false);
  });

  it("AltGraph is not Alt: it types @ and # on a Spanish keyboard", () => {
    const a = new AltSolo();
    a.down(t("AltGraph"));
    expect(a.up(t("AltGraph"))).toBe(false);
  });

  it("with another modifier held down it doesn't arm", () => {
    const a = new AltSolo();
    a.down(t("Alt", { ctrlKey: true }));
    expect(a.up(t("Alt"))).toBe(false);
  });

  it("a click or losing focus in between disarms it", () => {
    const a = new AltSolo();
    a.down(t("Alt"));
    a.release();
    expect(a.up(t("Alt"))).toBe(false);
  });

  it("a release with no prior press fires nothing", () => {
    expect(new AltSolo().up(t("Alt"))).toBe(false);
  });
});
