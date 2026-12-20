// The assistant panel's field (ADR 0186, bridge 118): Esc cancels a turn
// in flight, an empty Enter applies the newest order, and a sent text stays
// until the host takes it.

import { describe, expect, it } from "vitest";

import type { Screen } from "../src/render";
import { lastActionable, paintAssistant } from "../src/render/assistant";
import type { SlotDom } from "../src/render/dom";
import type { AssistantSlotView, AssistantTurnView, UiAction } from "../src/types";

function rig(): { dom: SlotDom; screen: Screen; sent: UiAction[] } {
  const root = document.createElement("section");
  root.dataset["role"] = "active";
  const dom = {
    root,
    scroller: document.createElement("div"),
    title: document.createElement("div"),
  } as unknown as SlotDom;
  const sent: UiAction[] = [];
  const screen = {
    t: (k: string) => k,
    send: (a: UiAction) => {
      sent.push(a);
    },
  } as unknown as Screen;
  return { dom, screen, sent };
}

const view = (over: Partial<AssistantSlotView>): AssistantSlotView => ({
  kind: "assistant",
  slot_id: 7,
  turns: [],
  pending: false,
  empty: "",
  ...over,
});

const order: AssistantTurnView = {
  kind: "order",
  text: "sel ext:pdf | cp >other",
  note: "",
  written_for: "",
  shell: "",
};
const reader: AssistantTurnView = {
  kind: "reader",
  text: "copy",
  note: "",
  written_for: "",
  shell: "",
};
const command: AssistantTurnView = {
  kind: "command",
  text: "systemctl --user restart pipewire",
  note: "Restarts the sound server.",
  written_for: "",
  shell: "sh",
};

function key(field: HTMLInputElement, k: string): void {
  field.dispatchEvent(
    new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }),
  );
}

// jsdom paints nothing, so it has no `scrollIntoView`.
Element.prototype.scrollIntoView = (): void => {};

describe("the assistant's field", () => {
  it("finds the newest order or command", () => {
    expect(lastActionable(view({}))).toBe(-1);
    expect(lastActionable(view({ turns: [order, reader, order, reader] }))).toBe(2);
    expect(lastActionable(view({ turns: [order, command, reader] }))).toBe(1);
  });

  it("paints a command with its shell, opens it, and copies it", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, view({ turns: [reader, command], first: 4 }));
    const item = dom.scroller.querySelector('li[data-kind="command"]') as HTMLElement;
    expect(item.textContent).toContain("systemctl --user restart pipewire");
    expect(item.textContent).toContain("Restarts the sound server.");
    expect(item.querySelector(".assistant-shell")?.textContent).toBe("sh");
    (item.querySelector(".assistant-apply") as HTMLButtonElement).click();
    expect(sent.at(-1)).toEqual({ action: "assistant_apply", slot_id: 7, turn: 5 });
    expect(item.querySelector(".assistant-apply")?.textContent).toContain(
      "assistant-open-terminal",
    );
    // Through the host's native clipboard, which says whether it worked.
    (item.querySelector(".assistant-copy") as HTMLButtonElement).click();
    expect(sent.at(-1)).toEqual({ action: "assistant_copy", slot_id: 7, turn: 5 });
    expect(item.querySelector(".assistant-lookalike")).toBeNull();
    expect(item.querySelector(".assistant-non-ascii")).toBeNull();

    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    key(field, "Enter");
    expect(sent.at(-1)).toEqual({ action: "assistant_apply", slot_id: 7, turn: 5 });
    expect(dom.scroller.querySelector(".assistant-hint")?.textContent).toContain(
      "assistant-hint-open",
    );
  });

  it("marks each letter outside ASCII in a command, and says so", () => {
    const { dom, screen } = rig();
    const lookalike = { ...command, text: "curl -O https://gіthub.com/x" };
    paintAssistant.call(screen, dom, view({ turns: [reader, lookalike] }));
    const item = dom.scroller.querySelector('li[data-kind="command"]') as HTMLElement;
    const marked = [...item.querySelectorAll(".assistant-lookalike")].map(
      (e) => e.textContent,
    );
    expect(marked).toEqual(["і"]);
    expect(item.querySelector(".assistant-command-text")?.textContent).toBe(
      lookalike.text,
    );
    expect(item.querySelector(".assistant-non-ascii")?.textContent).toContain(
      "assistant-command-non-ascii",
    );
  });

  it("Esc while thinking cancels; an empty Enter applies the newest order", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, view({ turns: [reader], pending: true }));
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    expect(field.readOnly).toBe(true);
    key(field, "Escape");
    expect(sent).toEqual([{ action: "assistant_cancel", slot_id: 7 }]);

    paintAssistant.call(screen, dom, view({ turns: [reader, order] }));
    key(field, "Enter");
    expect(sent.at(-1)).toEqual({ action: "assistant_apply", slot_id: 7, turn: 1 });
  });

  it("keeps the text until the host takes it", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, view({}));
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    field.value = "copy";
    key(field, "Enter");
    expect(sent).toEqual([{ action: "assistant_submit", slot_id: 7, text: "copy" }]);
    expect(field.value).toBe("copy");
    paintAssistant.call(screen, dom, view({}));
    // Refused: nothing new came, so the text stays.
    expect(field.value).toBe("copy");
    paintAssistant.call(screen, dom, view({ turns: [reader], pending: true }));
    expect(field.value).toBe("");
  });

  it("at the cap, Apply names the turn's number and a send still clears", () => {
    const { dom, screen, sent } = rig();
    const turns = Array.from({ length: 200 }, (_, i) => (i === 150 ? order : reader));
    paintAssistant.call(screen, dom, view({ turns, first: 40 }));
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    key(field, "Enter");
    expect(sent.at(-1)).toEqual({
      action: "assistant_apply",
      slot_id: 7,
      turn: 190,
    });
    field.value = "again";
    key(field, "Enter");
    // The host took it: the count stays 200, the oldest dropped.
    paintAssistant.call(screen, dom, view({ turns, first: 41, pending: true }));
    expect(field.value).toBe("");
  });

  it("the thinking row carries a cancel button", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, view({ pending: true }));
    (dom.scroller.querySelector(".assistant-cancel") as HTMLButtonElement).click();
    expect(sent).toEqual([{ action: "assistant_cancel", slot_id: 7 }]);
  });
});

describe("copying from the conversation", () => {
  const answer: AssistantTurnView = {
    kind: "answer",
    text: "There are 12 PNG files.",
    note: "",
    written_for: "",
    shell: "",
  };

  it("a repaint with the same turns keeps the list, and the selection on it", () => {
    // Replacing the list on every paint dropped whatever the reader was
    // selecting the moment any update arrived.
    const { dom, screen } = rig();
    paintAssistant.call(screen, dom, view({ turns: [reader, answer] }));
    const before = dom.scroller.querySelector(".assistant-turns");
    paintAssistant.call(screen, dom, view({ turns: [reader, answer] }));
    expect(dom.scroller.querySelector(".assistant-turns")).toBe(before);
    paintAssistant.call(screen, dom, view({ turns: [reader, answer, reader] }));
    expect(dom.scroller.querySelector(".assistant-turns")).not.toBe(before);
  });

  it("a click on the turns that activates the panel does not pull focus to the field", () => {
    // Focusing the field moves the selection into it: the drag that
    // started on an answer lost its text the moment the panel turned active.
    const { dom, screen } = rig();
    document.body.append(dom.root, dom.scroller);
    dom.root.dataset["role"] = "inactive";
    paintAssistant.call(screen, dom, view({ turns: [reader, answer] }));
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    const text = dom.scroller.querySelector(".assistant-turns li") as HTMLElement;
    text.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    dom.root.dataset["role"] = "active";
    paintAssistant.call(screen, dom, view({ turns: [reader, answer] }));
    expect(document.activeElement).not.toBe(field);
    // Activated any other way, the field still follows the keyboard.
    dom.root.dataset["role"] = "inactive";
    paintAssistant.call(screen, dom, view({ turns: [reader, answer] }));
    dom.root.dataset["role"] = "active";
    paintAssistant.call(screen, dom, view({ turns: [reader, answer] }));
    expect(document.activeElement).toBe(field);
    dom.root.remove();
    dom.scroller.remove();
  });
});
