// Settings → AI (ADR 0194), painted from the host's golden snapshot: the
// section's rows and the provider dialog.

import { describe, expect, it } from "vitest";

import { Screen } from "../src/render";
import { BRIDGE_VERSION } from "../src/types";
import type { HostCatalog, UiAction, ViewSnapshot } from "../src/types";
import { golden, realCatalog } from "./fixtures";

/** A screen on a clean DOM with the real catalogue; settings get their own
 *  root so the test can look only there. */
function mount(): { screen: Screen; sent: UiAction[]; settings: HTMLElement } {
  document.body.replaceChildren();
  const nodes = Array.from({ length: 21 }, () => document.createElement("div"));
  const root = document.createElement("main");
  document.body.append(root, ...nodes);
  const catalog: HostCatalog = {
    bridge_version: BRIDGE_VERSION,
    instance_id: "host-1",
    locale: "es",
    strings: realCatalog(),
    theme: {},
    measure: false,
  };
  const sent: UiAction[] = [];
  const el = (i: number): HTMLElement => nodes[i] as HTMLElement;
  const screen = new Screen(
    root,
    el(0),
    document.createElement("div"),
    el(1),
    el(2),
    el(3),
    el(4),
    el(5),
    el(6),
    el(7),
    el(8),
    el(9),
    el(10),
    el(11),
    el(12),
    el(13),
    el(14),
    el(15),
    el(16),
    el(17),
    el(18),
    el(19),
    el(20),
    document.createElement("div"),
    catalog,
    (a: UiAction) => sent.push(a),
  );
  return { screen, sent, settings: el(3) };
}

function snapshot(): ViewSnapshot {
  const updates = golden("updates.json");
  return updates["snapshot"] as ViewSnapshot;
}

describe("Settings → AI", () => {
  it("paints a provider row with where its key lives and what it reads", () => {
    const { screen, settings } = mount();
    screen.paint(snapshot());
    const row = settings.querySelector(".ai-provider") as HTMLElement;
    expect(row).not.toBeNull();
    expect(row.textContent).toContain("anthropic · claude-x");
    const key = row.querySelector(".ai-key") as HTMLElement;
    expect(key.textContent).toBe("clave en el llavero");
    expect(key.dataset["ok"]).toBe("true");
    const badges = [...row.querySelectorAll(".ai-badge")].map((b) => b.textContent);
    expect(badges).toEqual(["PDF", "imágenes"]);
    // The section's question after a first save is said, in its header.
    expect(settings.querySelector(".ai-notice")?.textContent).toBe(
      "¿Activar la IA ahora?",
    );
  });

  it("asks for the key in a password field that never shows it", () => {
    const { screen, settings } = mount();
    screen.paint(snapshot());
    const dialog = settings.querySelector(".ai-dialog") as HTMLElement;
    expect(dialog.getAttribute("role")).toBe("dialog");
    const key = dialog.querySelector("input.ai-key-input") as HTMLInputElement;
    expect(key.type).toBe("password");
    expect(key.autocomplete).toBe("off");
    // What the host knows of it is dots, as a placeholder.
    expect(key.value).toBe("");
    expect(key.placeholder).toBe("••••••••");
  });

  it("sends the fields whole with Test, and forgets the key it sent", () => {
    const { screen, sent, settings } = mount();
    screen.paint(snapshot());
    const dialog = settings.querySelector(".ai-dialog") as HTMLElement;
    const key = dialog.querySelector("input.ai-key-input") as HTMLInputElement;
    key.value = "sk-typed";
    (dialog.querySelector(".ai-test") as HTMLButtonElement).click();
    expect(sent.at(-1)).toEqual({
      action: "ai_dialog",
      op: { kind: "test" },
      form: { name: "anthropic", base_url: "", model: "", secret: "sk-typed" },
    });
    expect(key.value).toBe("");
  });

  it("offers the test's models and picks one by position", () => {
    const { screen, sent, settings } = mount();
    screen.paint(snapshot());
    const models = [...settings.querySelectorAll(".ai-model")] as HTMLButtonElement[];
    expect(models.map((m) => m.textContent)).toEqual(["claude-x", "claude-y"]);
    models[1]?.click();
    expect(sent.at(-1)).toMatchObject({
      action: "ai_dialog",
      op: { kind: "pick_model", index: 1 },
    });
  });

  it("keeps what is being typed across a repaint", () => {
    const { screen, settings } = mount();
    screen.paint(snapshot());
    const name = settings.querySelector("input.ai-name") as HTMLInputElement;
    name.value = "mine";
    screen.paint(snapshot());
    const again = settings.querySelector("input.ai-name") as HTMLInputElement;
    expect(again.value).toBe("mine");
  });
});
