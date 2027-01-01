/**
 * What the screen SHOWS, for the end-to-end harness (`scripts/gui-e2e`).
 * Sent only when `NORTE_GUI_TRACE` is on, which only a debug build honours.
 *
 * `innerText` and not the view model: it follows the layout, so it is what a
 * person sees (spaces collapsed by a flex row were invisible to the bridge,
 * 2026-10-15). jsdom has no `innerText`; `textContent` stands in there.
 */
export function traceProbes(doc: Document): Record<string, string> {
  const text = (el: HTMLElement | null): string => el?.innerText ?? el?.textContent ?? "";
  // One line: the harness compares with `contains`, and a menu's rows
  // are separated by newlines it does not care about.
  const flat = (el: HTMLElement | null): string => text(el).replace(/\s+/g, " ").trim();
  const q = (sel: string): HTMLElement | null => doc.querySelector<HTMLElement>(sel);
  // A pane's title WITHOUT its `@N` number (ADR 0204): the scenarios name
  // the folder, and the number in front broke every exact `active` check.
  const title = (slot: Element | null): string => {
    const all = flat(slot?.querySelector<HTMLElement>(".slot-title") ?? null);
    const n = flat(
      slot?.querySelector<HTMLElement>(".slot-title > .slot-number") ?? null,
    );
    return n !== "" && all.startsWith(`${n} `) ? all.slice(n.length + 1) : all;
  };
  const slots = [...doc.querySelectorAll<HTMLElement>(".slot")]
    .map((s) => title(s))
    .filter((t) => t !== "")
    .join(" | ");
  return {
    // Exact, not flattened: its spaces are what `expect-shown` checks.
    goto: text(q(".palette-query")),
    active: title(q('.slot[data-role="active"]')),
    cursor: flat(q('.slot[data-role="active"] .row[aria-selected="true"]')),
    slots,
    // The `@N` numbers `title` leaves out, in slot order.
    numbers: [...doc.querySelectorAll<HTMLElement>(".slot-title > .slot-number")]
      .map((n) => flat(n))
      .join(" "),
    // The open menu's items: `.menu` is the bar AND the drop-down.
    menu: flat(q(".menu-items")),
    // The bar's titles, and the document's language (ADR 0188): what a live
    // language switch has to change.
    menubar: flat(q(".menubar")),
    lang: doc.documentElement.lang,
    context: flat(q(".context-menu")),
    dialog: flat(q(".dialog")),
    // The assistant's context line and its `/`/`@` picker (ADR 0204).
    chat: flat(q(".assistant-context")),
    chatpick: flat(q(".assistant-skills:not([hidden])")),
    // What the assistant's line holds: where typed letters landed.
    chatline: doc.querySelector<HTMLInputElement>("input.assistant-input")?.value ?? "",
    // The first-run welcome's current step (ADR 0209).
    welcome: flat(q('.welcome-step[aria-current="step"]')),
    // The tour's stop and where it points (ADR 0210).
    tour: flat(q(".tour-title")),
    tourwhere: flat(q(".tour-where")),
    // What the slots are, in order: a layout change is seen here.
    kinds: [...doc.querySelectorAll<HTMLElement>(".slot[data-kind]")]
      .map((s) => s.dataset["kind"] ?? "")
      .join(" "),
    // The overlays that are up (help, settings, theme, menu…), by id.
    open: [...doc.querySelectorAll<HTMLElement>('[id][data-open="true"]')]
      .map((el) => el.id)
      .join(" "),
    focus: describeFocus(doc),
    tone: tone(doc),
    // The scale the webview paints at (GDK_SCALE=2 → "2").
    dpr: String(doc.defaultView?.devicePixelRatio ?? ""),
    // The dialog answer Enter gives, by its choice id ("" when none).
    default:
      doc.querySelector<HTMLElement>('.choices button[data-default="true"]')?.dataset[
        "choice"
      ] ?? "",
    // The window's logical size, `WxH`: what a restored geometry must match.
    viewport: `${doc.defaultView?.innerWidth ?? ""}x${doc.defaultView?.innerHeight ?? ""}`,
  };
}

/** The focused element as `tag.class[label]`: enough to tell a dialog's
 *  button from the box's field without dumping the DOM. */
function describeFocus(doc: Document): string {
  const el = doc.activeElement;
  if (el === null || el === doc.body) {
    return "body";
  }
  const cls =
    typeof el.className === "string" && el.className !== ""
      ? `.${el.className.split(/\s+/).join(".")}`
      : "";
  // A dialog's answer is named by its choice id, which no translation moves.
  const label =
    el.getAttribute("aria-label") ?? (el as HTMLElement).dataset["choice"] ?? null;
  return `${el.tagName.toLowerCase()}${cls}${label === null ? "" : `[${label}]`}`;
}

/** `dark` or `light`: the body's painted background, by its luminance. */
function tone(doc: Document): string {
  const view = doc.defaultView;
  if (view === null) {
    return "";
  }
  const bg = view.getComputedStyle(doc.body).backgroundColor;
  const m = /rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(bg);
  if (m === null) {
    return "";
  }
  const [r, g, b] = [m[1], m[2], m[3]].map(Number) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 128 ? "dark" : "light";
}
