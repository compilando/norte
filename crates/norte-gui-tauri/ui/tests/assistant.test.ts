// The assistant panel's field (ADR 0186, bridge 118): Esc cancels a turn
// in flight, an empty Enter applies the newest order, and a sent text stays
// until the host takes it.

import { describe, expect, it } from "vitest";

import type { Screen } from "../src/render";
import { completing, lastActionable, paintAssistant } from "../src/render/assistant";
import type { SlotDom } from "../src/render/dom";
import type {
  AssistantPaneView,
  AssistantSlotView,
  AssistantTurnView,
  MentionItemView,
  UiAction,
} from "../src/types";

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

  it("Tab completes what is being typed, and otherwise leaves for the host", () => {
    expect(completing("")).toBe(false);
    expect(completing("copy the pdfs")).toBe(false);
    expect(completing("/cou")).toBe(true);
    expect(completing("/count ")).toBe(false);
    expect(completing("unzip @pho")).toBe(true);
    expect(completing("unzip @photos.zip ")).toBe(false);

    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, view({}));
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    field.value = "hola";
    const tab = new KeyboardEvent("keydown", {
      key: "Tab",
      bubbles: true,
      cancelable: true,
    });
    field.dispatchEvent(tab);
    // Not taken: the document sends it to the host as `pane.switch`.
    expect(tab.defaultPrevented).toBe(false);
    expect(sent).toEqual([]);
    field.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Tab", shiftKey: true, cancelable: true }),
    );
    expect(sent).toEqual([
      {
        action: "key",
        key: "Escape",
        ctrl: false,
        alt: false,
        shift: false,
        meta: false,
      },
    ]);
    field.value = "unzip @pho";
    const completes = new KeyboardEvent("keydown", { key: "Tab", cancelable: true });
    field.dispatchEvent(completes);
    expect(completes.defaultPrevented).toBe(true);
  });

  it("clears once the text lands as a turn, even with no turn in flight", () => {
    // The assistant off: the host answers at once, with the reader's line
    // and why nothing ran — never pending — and the line kept the text.
    const { dom, screen } = rig();
    paintAssistant.call(screen, dom, view({ turns: [reader] }));
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    field.value = "copy";
    key(field, "Enter");
    // The OLD "copy" turn is not this one.
    paintAssistant.call(screen, dom, view({ turns: [reader] }));
    expect(field.value).toBe("copy");
    const off: AssistantTurnView = { ...reader, kind: "failed", text: "off" };
    paintAssistant.call(screen, dom, view({ turns: [reader, reader, off] }));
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

// A run's steps (bridge 127, ADR 0199).
describe("the assistant's steps", () => {
  const steps = (over: Partial<AssistantTurnView>): AssistantTurnView => ({
    kind: "steps",
    text: "2 steps · 0.4 s",
    note: "",
    written_for: "",
    shell: "",
    rows: ["find ⟨mem⟩/casa … 3", "stat ⟨mem⟩/casa/a"],
    unfolded: false,
    found: "",
    ...over,
  });

  it("folds a run's steps into one line and unfolds them", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, view({ turns: [reader, steps({})], first: 3 }));
    const toggle = dom.scroller.querySelector(".assistant-steps") as HTMLButtonElement;
    expect(toggle.textContent).toContain("2 steps · 0.4 s");
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(dom.scroller.querySelectorAll(".assistant-step-row")).toHaveLength(0);
    toggle.click();
    expect(sent).toEqual([{ action: "assistant_unfold", slot_id: 7, turn: 4 }]);
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader, steps({ unfolded: true })], first: 3 }),
    );
    const rows = [...dom.scroller.querySelectorAll(".assistant-step-row")];
    expect(rows.map((r) => r.textContent)).toEqual([
      "find ⟨mem⟩/casa … 3",
      "stat ⟨mem⟩/casa/a",
    ]);
    expect(
      dom.scroller.querySelector(".assistant-steps")?.getAttribute("aria-expanded"),
    ).toBe("true");
  });

  it("offers See the N on found files and sends assistant_apply", () => {
    const { dom, screen, sent } = rig();
    const turns = [reader, steps({ found: "See the 3" }), reader];
    paintAssistant.call(screen, dom, view({ turns, first: 2 }));
    const found = dom.scroller.querySelector(".assistant-found") as HTMLButtonElement;
    expect(found.textContent).toContain("See the 3");
    found.click();
    expect(sent).toEqual([{ action: "assistant_apply", slot_id: 7, turn: 3 }]);
    // The newest thing to act on: an empty Enter opens it too.
    expect(lastActionable(view({ turns }))).toBe(1);
    expect(lastActionable(view({ turns: [steps({})] }))).toBe(-1);
  });

  // The table a run built (bridge 131, ADR 0202).
  const table = (over: Partial<AssistantTurnView>): AssistantTurnView => ({
    kind: "table",
    text: "table: 2 rows · 1 failed",
    note: "",
    written_for: "",
    shell: "",
    unfolded: false,
    columns: ["file", "issuer"],
    cells: [
      ["a.pdf", "<b>ACME</b>"],
      ["b.pdf", "no text in it"],
    ],
    failed: [false, true],
    ...over,
  });

  it("paints a table with headers and failed rows", () => {
    const { dom, screen } = rig();
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader, table({ unfolded: true, note: "… 5 more" })], first: 0 }),
    );
    const t = dom.scroller.querySelector("table.assistant-table") as HTMLTableElement;
    const heads = [...t.querySelectorAll("th")];
    expect(heads.map((h) => h.textContent)).toEqual(["file", "issuer"]);
    expect(heads.every((h) => h.getAttribute("scope") === "col")).toBe(true);
    const rows = [...t.querySelectorAll("tbody tr")];
    expect(rows).toHaveLength(2);
    // Cells are text, never markup.
    expect(rows[0]?.querySelectorAll("td")[1]?.textContent).toBe("<b>ACME</b>");
    expect(t.querySelector("b")).toBeNull();
    expect(rows.map((r) => r.hasAttribute("data-failed"))).toEqual([false, true]);
    expect(dom.scroller.textContent).toContain("… 5 more");
  });

  it("the summary unfolds it", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader, table({ note: "… 5 more" })], first: 3 }),
    );
    expect(dom.scroller.querySelector("table")).toBeNull();
    expect(dom.scroller.textContent).not.toContain("… 5 more");
    const toggle = dom.scroller.querySelector(
      ".assistant-table-toggle",
    ) as HTMLButtonElement;
    expect(toggle.textContent).toContain("table: 2 rows · 1 failed");
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    toggle.click();
    expect(sent).toEqual([{ action: "assistant_unfold", slot_id: 7, turn: 4 }]);
  });

  it("lists matching skills under a slash", () => {
    const { dom, screen } = rig();
    const skills = [
      { name: "count", description: "Counts files." },
      { name: "copy-list", description: "Copies a list." },
      { name: "find", description: "Finds files." },
    ];
    paintAssistant.call(screen, dom, view({ skills }));
    const field = dom.scroller.querySelector(".assistant-input") as HTMLInputElement;
    const picker = (): string[] =>
      [...dom.scroller.querySelectorAll(".assistant-skill-name")].map(
        (e) => e.textContent ?? "",
      );
    field.value = "/co";
    field.dispatchEvent(new Event("input"));
    expect(picker()).toEqual(["/count", "/copy-list"]);
    key(field, "Tab");
    expect(field.value, "two match: Tab completes nothing").toBe("/co");
    field.value = "/cou";
    field.dispatchEvent(new Event("input"));
    key(field, "Tab");
    expect(field.value).toBe("/count ");
    expect(picker(), "a space ends the name").toEqual([]);
  });

  it("the @ picker lists panes then entries and Tab completes", () => {
    const { dom, screen } = rig();
    const mentions: MentionItemView[] = [
      { label: "@1 ~/casa", insert: "@1", kind: "pane" },
      { label: "@2 ~/obra", insert: "@2", kind: "pane" },
      { label: "informe.pdf", insert: "@informe.pdf", kind: "file" },
      { label: "info", insert: "@info/", kind: "dir" },
      { label: "notas.txt", insert: "@notas.txt", kind: "file" },
    ];
    paintAssistant.call(screen, dom, view({ mentions }));
    const field = dom.scroller.querySelector(".assistant-input") as HTMLInputElement;
    const picker = (): string[] =>
      [...dom.scroller.querySelectorAll(".assistant-skill-name")].map(
        (e) => e.textContent ?? "",
      );
    const type = (s: string): void => {
      field.value = s;
      field.dispatchEvent(new Event("input"));
    };
    type("copia @");
    expect(picker(), "panes first").toEqual([
      "@1 ~/casa",
      "@2 ~/obra",
      "informe.pdf",
      "info",
      "notas.txt",
    ]);
    type("copia @inf");
    expect(picker()).toEqual(["informe.pdf", "info"]);
    key(field, "Tab");
    expect(field.value, "the common prefix, no space").toBe("copia @info");
    type("copia @no");
    key(field, "Tab");
    expect(field.value, "one match: whole, then a space").toBe("copia @notas.txt ");
    type("ver @info");
    key(field, "Tab");
    expect(field.value, "two still match").toBe("ver @info");
    type("ver @infor");
    key(field, "Tab");
    expect(field.value).toBe("ver @informe.pdf ");
    type("@folder ");
    expect(picker(), "@folder keeps folders").toEqual(["info"]);
    type("@pane ");
    expect(picker(), "@pane keeps panes").toEqual(["@1 ~/casa", "@2 ~/obra"]);
    type("@fichero ");
    expect(picker(), "category words are English").toEqual([]);
    type("@2");
    key(field, "Tab");
    expect(field.value).toBe("@2 ");
  });

  it("says which panes the next message works on", () => {
    const { dom, screen } = rig();
    const context: AssistantPaneView[] = [
      { n: 1, display: "~/casa", active: true, in_reach: true },
      { n: 2, display: "~/obra", active: false, in_reach: true },
      { n: 3, display: "sftp://obra/", active: false, in_reach: false },
    ];
    paintAssistant.call(screen, dom, view({ context }));
    const panes = [...dom.scroller.querySelectorAll(".assistant-context-pane")];
    expect(panes.map((p) => p.textContent)).toEqual([
      "@1 ~/casa",
      "@2 ~/obra",
      "@3 sftp://obra/",
    ]);
    expect(panes[0]?.getAttribute("aria-current")).toBe("true");
    expect((panes[2] as HTMLElement | undefined)?.dataset["reach"]).toBe("out");
    expect(panes[2]?.getAttribute("title")).toBe("assistant-context-out");
  });

  it("has a folded guide to naming things with @", () => {
    const { dom, screen } = rig();
    paintAssistant.call(screen, dom, view({}));
    const guide = dom.scroller.querySelector(".assistant-guide") as HTMLDetailsElement;
    expect(guide.open).toBe(false);
    expect(guide.querySelector("summary")?.textContent).toBe(
      "assistant-mentions-help-title",
    );
    expect(guide.querySelectorAll("li").length).toBeGreaterThan(0);
    // Painting again keeps the one guide, and whether the reader opened it.
    guide.open = true;
    paintAssistant.call(screen, dom, view({}));
    const again = dom.scroller.querySelectorAll(".assistant-guide");
    expect(again.length).toBe(1);
    expect((again[0] as HTMLDetailsElement).open).toBe(true);
  });

  it("lists a broken skill with its reason and never completes it", () => {
    const { dom, screen } = rig();
    const skills = [
      { name: "bad", description: "", broken: "broken: bad.md: unknown tool read" },
    ];
    paintAssistant.call(screen, dom, view({ skills }));
    const field = dom.scroller.querySelector(".assistant-input") as HTMLInputElement;
    field.value = "/b";
    field.dispatchEvent(new Event("input"));
    const item = dom.scroller.querySelector(".assistant-skill") as HTMLElement;
    expect(item.dataset["broken"]).toBe("true");
    expect(item.textContent).toContain("unknown tool read");
    key(field, "Tab");
    expect(field.value).toBe("/b");
    item.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    expect(field.value, "a click does not complete it either").toBe("/b");
  });

  it("paints live steps while the run works", () => {
    const { dom, screen } = rig();
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader], pending: true, live: ["find ⟨mem⟩/casa … 3"] }),
    );
    const live = [...dom.scroller.querySelectorAll(".assistant-live-row")];
    expect(live.map((r) => r.textContent)).toEqual(["find ⟨mem⟩/casa … 3"]);
    expect(dom.scroller.querySelector(".assistant-thinking")).not.toBeNull();
  });
});

// Reading asks first (ADR 0200, bridge 128).
describe("the assistant's question", () => {
  const consent = {
    lines: [
      "Send the content of these files to work? 1 files · 5 B",
      "  /casa/notas.txt",
    ],
    offers_always: true,
  };
  const cap = {
    lines: ["Files sent in this run: 20 — that is the cap. Go on?"],
    offers_always: false,
    cap: true,
  };
  // A skill the model chose: once or no, never always.
  const chosen = { ...consent, offers_always: false };

  it("paints the consent card with three buttons", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader], pending: true, ask: consent }),
    );
    const card = dom.scroller.querySelector(".assistant-ask") as HTMLElement;
    expect(card).not.toBeNull();
    expect(card.getAttribute("role")).toBe("alertdialog");
    expect(card.textContent).toContain("/casa/notas.txt");
    const buttons = [...card.querySelectorAll("button")];
    expect(buttons.map((b) => b.textContent)).toEqual([
      "1 assistant-ask-once",
      "2 assistant-ask-always",
      "3 assistant-ask-no",
    ]);
    buttons[1]?.click();
    expect(sent).toEqual([{ action: "assistant_answer", slot_id: 7, answer: "always" }]);
    // While asking, the run is not "thinking": the card replaces the cursor.
    expect(dom.scroller.querySelector(".assistant-thinking")).toBeNull();
  });

  it("a cap card offers continue and stop only", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, view({ turns: [reader], pending: true, ask: cap }));
    const buttons = [...dom.scroller.querySelectorAll(".assistant-ask button")];
    expect(buttons.map((b) => b.textContent)).toEqual([
      "1 assistant-ask-continue",
      "2 assistant-ask-stop",
    ]);
    (buttons[1] as HTMLButtonElement).click();
    expect(sent).toEqual([{ action: "assistant_answer", slot_id: 7, answer: "no" }]);
  });

  it("a consent whose skill the model chose offers once and no", () => {
    const { dom, screen } = rig();
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader], pending: true, ask: chosen }),
    );
    const buttons = [...dom.scroller.querySelectorAll(".assistant-ask button")];
    expect(buttons.map((b) => b.textContent)).toEqual([
      "1 assistant-ask-once",
      "2 assistant-ask-no",
    ]);
  });

  // A yes is never a key typed ahead: Enter is no answer (and does not
  // reach the listing), and a digit on a line being typed is typed.
  it("digits and Escape answer; Enter does not", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader], pending: true, ask: consent }),
    );
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    const enter = new KeyboardEvent("keydown", {
      key: "Enter",
      bubbles: true,
      cancelable: true,
    });
    field.dispatchEvent(enter);
    expect(enter.defaultPrevented).toBe(true);
    expect(sent).toEqual([]);
    key(field, "1");
    key(field, "Escape");
    key(field, "2");
    expect(sent).toEqual([
      { action: "assistant_answer", slot_id: 7, answer: "once" },
      { action: "assistant_answer", slot_id: 7, answer: "no" },
      { action: "assistant_answer", slot_id: 7, answer: "always" },
    ]);
  });

  it("a digit on a line being typed is typed, not an answer", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader], pending: true, ask: consent }),
    );
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    field.value = "page ";
    const two = new KeyboardEvent("keydown", {
      key: "2",
      bubbles: true,
      cancelable: true,
    });
    field.dispatchEvent(two);
    expect(two.defaultPrevented).toBe(false);
    expect(sent).toEqual([]);
  });

  // The buttons are numbered with no gap: on a cap card 2 is stop, and 3,
  // the old habit, still is.
  it("on a cap card 2 stops", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, view({ turns: [reader], pending: true, ask: cap }));
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    key(field, "2");
    key(field, "3");
    expect(sent).toEqual([
      { action: "assistant_answer", slot_id: 7, answer: "no" },
      { action: "assistant_answer", slot_id: 7, answer: "no" },
    ]);
  });
});

// ADR 0201: the run asks to run a command; it is read whole, a "no" can
// say why, and while it runs Esc stops it and not the run.
describe("the assistant's command card", () => {
  const line = "img2pdf a.jpg b.jpg -o out.pdf && echo " + "x".repeat(300);
  const command = {
    lines: ["join them", "Run it in /casa?", "Isolated · work will see what it prints"],
    offers_always: true,
    command: line,
    always: "always img2pdf echo here",
  };
  const asking = (): AssistantSlotView =>
    view({ turns: [reader], pending: true, ask: command });

  // Scripts and $OUT (bridge 132, spec 2026-12-22).
  it("paints the script body as text", () => {
    const { dom, screen, sent } = rig();
    const script = {
      lines: [
        "rename them",
        "Run it in /casa?",
        "Isolated · work will see what it prints",
      ],
      offers_always: false,
      body: ["for f in *.jpg", 'do  echo "<b>$f</b>"', "done"],
      script: "shell script · 3 lines",
      writes: "Writes in this folder — cannot be undone",
      writes_warn: true,
    };
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader], pending: true, ask: script }),
    );
    const code = dom.scroller.querySelector(".assistant-ask code") as HTMLElement;
    expect(code.textContent).toBe('for f in *.jpg\ndo  echo "<b>$f</b>"\ndone');
    expect(code.querySelector("b")).toBeNull();
    expect(dom.scroller.querySelector(".assistant-ask-script")?.textContent).toContain(
      "shell script · 3 lines",
    );
    const writes = dom.scroller.querySelector(".assistant-ask-writes") as HTMLElement;
    expect(writes.textContent).toContain("cannot be undone");
    expect(writes.classList.contains("warn")).toBe(true);
    // A script's "no" asks why, as a line's does.
    (dom.scroller.querySelector('[data-answer="no"]') as HTMLButtonElement).click();
    expect(sent).toEqual([]);
  });

  it("the import line has an Undo button", () => {
    const { dom, screen, sent } = rig();
    const imported: AssistantTurnView = {
      kind: "imported",
      text: "2 new files: a.pdf, b.pdf",
      note: "",
      written_for: "",
      shell: "",
      undo: "Undo",
    };
    const turns = [reader, imported];
    paintAssistant.call(screen, dom, view({ turns, first: 0 }));
    const row = dom.scroller.querySelector(".assistant-imported") as HTMLElement;
    expect(row.textContent).toContain("2 new files");
    const undo = row.querySelector("button") as HTMLButtonElement;
    expect(undo.textContent).toContain("Undo");
    undo.click();
    expect(sent).toEqual([{ action: "assistant_apply", slot_id: 7, turn: 1 }]);
    expect(lastActionable(view({ turns }))).toBe(1);
    expect(lastActionable(view({ turns: [{ ...imported, undo: "" }] }))).toBe(-1);
  });

  it("shows the whole line as code and names the programs on always", () => {
    const { dom, screen } = rig();
    paintAssistant.call(screen, dom, asking());
    const code = dom.scroller.querySelector(".assistant-ask code") as HTMLElement;
    expect(code.textContent).toBe(line);
    const buttons = [...dom.scroller.querySelectorAll(".assistant-ask button")];
    expect(buttons.map((b) => b.textContent)).toEqual([
      "1 assistant-ask-run",
      "2 always img2pdf echo here",
      "3 assistant-ask-no-note",
    ]);
  });

  // 2026-12-23: the card led with "▸ run in /home/…" and ended with
  // "Why: …". It reads as a sentence now: why, the question, what that
  // means; a script folded under its header until Space.
  it("the card says what it will do first", () => {
    const { dom, screen } = rig();
    const script = {
      lines: [
        "Unpack the zip",
        "¿Lo ejecuto en ~/Downloads?",
        "Aislado · OpenAI verá lo que imprima",
      ],
      offers_always: false,
      body: ["import zipfile", "zipfile.ZipFile('C10.zip').extractall()"],
      script: "Script de Python · 2 líneas",
      writes: "Crea ficheros nuevos; podrás deshacerlo",
      writes_warn: false,
    };
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader], pending: true, ask: script }),
    );
    const card = dom.scroller.querySelector(".assistant-ask") as HTMLElement;
    const rows = [...card.children].map((c) => c.textContent ?? "");
    expect(rows[0]).toBe("Unpack the zip");
    expect(rows[1]).toContain("¿Lo ejecuto en ~/Downloads?");
    expect(card.textContent).not.toContain("Por qué:");
    const pre = card.querySelector(".assistant-ask-command") as HTMLElement;
    expect(pre.hidden).toBe(true);
    expect(card.querySelector(".assistant-ask-script")?.textContent).toContain(
      "Script de Python · 2 líneas",
    );
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    key(field, " ");
    expect(
      (dom.scroller.querySelector(".assistant-ask-command") as HTMLElement).hidden,
    ).toBe(false);
    const buttons = [...card.querySelectorAll("button[data-answer]")];
    expect(buttons.map((b) => b.textContent)).toEqual([
      "1 assistant-ask-run",
      "2 assistant-ask-no-note",
    ]);
  });

  it("3 asks why, and Enter sends no with the note", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, asking());
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    key(field, "3");
    expect(sent).toEqual([]);
    expect(field.readOnly).toBe(false);
    expect(field.placeholder).toBe("assistant-note-prompt");
    // Digits are the note now, not answers.
    const one = new KeyboardEvent("keydown", {
      key: "1",
      bubbles: true,
      cancelable: true,
    });
    field.dispatchEvent(one);
    expect(one.defaultPrevented).toBe(false);
    field.value = "use pdfunite";
    key(field, "Enter");
    expect(sent).toEqual([
      { action: "assistant_answer", slot_id: 7, answer: "no", note: "use pdfunite" },
    ]);
    expect(field.value).toBe("");
  });

  it("Esc while noting is a plain no", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, asking());
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    key(field, "3");
    field.value = "half typed";
    key(field, "Escape");
    expect(sent).toEqual([{ action: "assistant_answer", slot_id: 7, answer: "no" }]);
  });

  it("a note the card took away with it leaves no text to send", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, asking());
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    key(field, "3");
    field.value = "half a reason";
    // 1 clicked meanwhile, then the run ends: the card is gone.
    const once = dom.scroller.querySelector(
      '.assistant-ask button[data-answer="once"]',
    ) as HTMLButtonElement;
    once.click();
    paintAssistant.call(screen, dom, view({ turns: [reader], pending: false }));
    expect(sent).toEqual([{ action: "assistant_answer", slot_id: 7, answer: "once" }]);
    expect(field.value).toBe("");
    expect(field.placeholder).toBe("assistant-placeholder");
  });

  it("the no button asks why too", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(screen, dom, asking());
    const no = dom.scroller.querySelector(
      '.assistant-ask button[data-answer="no"]',
    ) as HTMLButtonElement;
    no.click();
    expect(sent).toEqual([]);
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    expect(field.placeholder).toBe("assistant-note-prompt");
  });

  it("while a command runs: its tail, Stop, and Esc stop it", () => {
    const { dom, screen, sent } = rig();
    paintAssistant.call(
      screen,
      dom,
      view({ turns: [reader], pending: true, running: true, tail: ["page 1", "page 2"] }),
    );
    const tail = [...dom.scroller.querySelectorAll(".assistant-tail-line")];
    expect(tail.map((l) => l.textContent)).toEqual(["page 1", "page 2"]);
    const stop = dom.scroller.querySelector(
      ".assistant-stop-command",
    ) as HTMLButtonElement;
    expect(stop.textContent).toBe("assistant-stop-command");
    stop.click();
    const field = dom.scroller.querySelector("input") as HTMLInputElement;
    key(field, "Escape");
    expect(sent).toEqual([
      { action: "assistant_stop_command", slot_id: 7 },
      { action: "assistant_stop_command", slot_id: 7 },
    ]);
  });
});
