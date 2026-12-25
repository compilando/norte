// Who holds the keyboard while something modal is up (`render/focus.ts`).

import { afterEach, describe, expect, it } from "vitest";

import { FocusKeeper, cycleFocus, topModal } from "../src/render/focus";

function layer(open: boolean): HTMLElement {
  const el = document.createElement("div");
  el.dataset["open"] = String(open);
  document.body.append(el);
  return el;
}

/** A pane with a text field, active or not. */
function paneField(active: boolean): HTMLInputElement {
  const slot = document.createElement("div");
  slot.className = "slot";
  slot.dataset["role"] = active ? "active" : "";
  const input = document.createElement("input");
  slot.append(input);
  document.body.append(slot);
  return input;
}

afterEach(() => {
  document.body.replaceChildren();
});

describe("topModal", () => {
  it("is the last open layer, and a dialog beats them all", () => {
    const a = layer(true);
    const b = layer(false);
    const c = layer(true);
    const dialogs = document.createElement("div");
    expect(topModal([a, b, c], dialogs)).toBe(c);
    dialogs.append(document.createElement("div"));
    expect(topModal([a, b, c], dialogs)).toBe(dialogs);
    expect(topModal([b], document.createElement("div"))).toBeNull();
  });
});

describe("FocusKeeper", () => {
  it("takes the keys from a field under a modal and gives them back after", () => {
    const keeper = new FocusKeeper();
    const chat = paneField(true);
    chat.focus();
    const picker = layer(true);
    keeper.settle(picker, document);
    expect(document.activeElement).toBe(document.body);
    // Still up on the next paint: nothing changes.
    keeper.settle(picker, document);
    expect(document.activeElement).toBe(document.body);
    keeper.settle(null, document);
    expect(document.activeElement).toBe(chat);
  });

  it("leaves alone a field that is inside the modal", () => {
    const keeper = new FocusKeeper();
    const dialogs = document.createElement("div");
    const own = document.createElement("input");
    dialogs.append(own);
    document.body.append(dialogs);
    own.focus();
    keeper.settle(dialogs, document);
    expect(document.activeElement).toBe(own);
  });

  it("does not give the keys back to a pane that is no longer active", () => {
    const keeper = new FocusKeeper();
    const chat = paneField(true);
    chat.focus();
    keeper.settle(layer(true), document);
    chat.closest<HTMLElement>(".slot")?.setAttribute("data-role", "");
    keeper.settle(null, document);
    expect(document.activeElement).toBe(document.body);
  });

  it("does not steal the focus from what took it meanwhile", () => {
    const keeper = new FocusKeeper();
    const chat = paneField(true);
    chat.focus();
    keeper.settle(layer(true), document);
    const other = paneField(true);
    other.focus();
    keeper.settle(null, document);
    expect(document.activeElement).toBe(other);
  });
});

describe("cycleFocus", () => {
  it("walks the controls and wraps around both ways", () => {
    const box = document.createElement("div");
    const input = document.createElement("input");
    const ok = document.createElement("button");
    const cancel = document.createElement("button");
    box.append(input, ok, cancel);
    document.body.append(box);
    cycleFocus(box, false, document);
    expect(document.activeElement).toBe(input);
    cycleFocus(box, false, document);
    cycleFocus(box, false, document);
    expect(document.activeElement).toBe(cancel);
    cycleFocus(box, false, document);
    expect(document.activeElement).toBe(input);
    cycleFocus(box, true, document);
    expect(document.activeElement).toBe(cancel);
  });
});
