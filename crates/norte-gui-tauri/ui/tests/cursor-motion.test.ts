import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

// The listing's cursor moves INSTANTLY. A held arrow repeats every ~33ms;
// an 80ms fade on `.row` never reached full color while repeating, so the
// cursor trailed behind the key, and its `color` flipped at once over a
// background still fading in — light text on a light row.
describe("listing rows do not animate", () => {
  const css = readFileSync(resolve(process.cwd(), "src/style.css"), "utf8");
  // `.row` itself, not `.row-check` and friends.
  const rowSelector = /(^|[\s,>+~(])\.row(?![\w-])/;

  it("no rule on .row declares a transition", () => {
    const offenders: string[] = [];
    for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      const selector = (m[1] ?? "").replace(/\/\*[\s\S]*?\*\//g, "").trim();
      const body = m[2] ?? "";
      const transition = /transition\s*:\s*([^;]+)/.exec(body);
      if (rowSelector.test(selector) && transition && transition[1]?.trim() !== "none") {
        offenders.push(selector);
      }
    }
    expect(offenders).toEqual([]);
  });
});
