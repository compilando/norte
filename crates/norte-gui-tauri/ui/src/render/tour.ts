// The tour (ADR 0210): the stop's area lit, the rest dimmed, and a note
// with the reader's keys. The host sends the stop already translated; which
// element is "the area" is this side's business, because only the renderer
// knows what is painted — when it is not on screen, the note says where to
// find it (`where_`).

import type { Screen } from "../render";
import type { TourView } from "../types";

/** The elements each area of the host's stops stands for. */
const AREAS: Record<string, string> = {
  listings: '.slot[data-kind="browser"]',
  places: '.slot[data-kind="places"]',
  menubar: ".menubar",
  commandbox: "#commandbar",
};

/** The box around every visible element `selector` matches, or `null`. */
export function areaRect(doc: Document, area: string | null): DOMRect | null {
  const selector = area === null ? undefined : AREAS[area];
  if (selector === undefined) {
    return null;
  }
  let box: { l: number; t: number; r: number; b: number } | null = null;
  for (const e of doc.querySelectorAll<HTMLElement>(selector)) {
    const r = e.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) {
      continue;
    }
    box =
      box === null
        ? { l: r.left, t: r.top, r: r.right, b: r.bottom }
        : {
            l: Math.min(box.l, r.left),
            t: Math.min(box.t, r.top),
            r: Math.max(box.r, r.right),
            b: Math.max(box.b, r.bottom),
          };
  }
  return box === null ? null : new DOMRect(box.l, box.t, box.r - box.l, box.b - box.t);
}

function el<K extends keyof HTMLElementTagNameMap>(
  doc: Document,
  tag: K,
  cls: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const e = doc.createElement(tag);
  e.className = cls;
  if (text !== undefined) {
    e.textContent = text;
  }
  return e;
}

/** The tour's root, for the modal layers list, once it exists. */
export function tourLayer(doc: Document): HTMLElement[] {
  const root = doc.getElementById("tour");
  return root === null ? [] : [root];
}

/** Paints the tour, or takes it away. */
export function paintTour(this: Screen, tour: TourView | null): void {
  const doc = this.root.ownerDocument;
  let root = doc.getElementById("tour");
  if (root === null) {
    root = doc.createElement("div");
    root.id = "tour";
    // BEFORE the dialogs, like the welcome: a question that arrives while
    // the tour is up is painted on top of it, not under it.
    this.dialogsRoot.before(root);
    // A click anywhere goes on (spec); the ✕ has its own.
    root.addEventListener("click", () => {
      this.send({ action: "tour_next" });
    });
  }
  if (tour === null) {
    root.replaceChildren();
    root.dataset["open"] = "false";
    return;
  }
  root.dataset["open"] = "true";
  const lit = areaRect(doc, tour.area ?? null);
  const spot = el(doc, "div", "tour-spot");
  if (lit === null) {
    spot.dataset["none"] = "true";
  } else {
    spot.style.left = `${String(lit.left)}px`;
    spot.style.top = `${String(lit.top)}px`;
    spot.style.width = `${String(lit.width)}px`;
    spot.style.height = `${String(lit.height)}px`;
  }
  const note = el(doc, "section", "tour-note");
  note.setAttribute("role", "dialog");
  note.setAttribute("aria-label", tour.title);
  const close = el(doc, "button", "tour-close", "✕");
  close.type = "button";
  close.setAttribute("aria-label", "Esc");
  close.addEventListener("click", (e) => {
    e.stopPropagation();
    this.send({ action: "tour_close" });
  });
  note.append(
    close,
    el(doc, "h2", "tour-title", tour.title),
    el(doc, "p", "tour-text", tour.text),
  );
  if (lit === null && tour.where_ !== "") {
    note.append(el(doc, "p", "tour-where", tour.where_));
  }
  if (tour.keys.length > 0) {
    const keys = el(doc, "ul", "tour-keys");
    for (const k of tour.keys) {
      const li = el(doc, "li", "tour-key");
      li.append(
        el(doc, k.bound ? "kbd" : "span", "tour-chord", k.chord),
        el(doc, "span", "tour-label", k.label),
      );
      keys.append(li);
    }
    note.append(keys);
  }
  note.append(el(doc, "p", "tour-hint", tour.hint));
  root.replaceChildren(spot, note);
  // Under the lit area if it fits, else above it, else centred.
  const h = note.offsetHeight;
  const w = note.offsetWidth;
  const vh = doc.defaultView?.innerHeight ?? 0;
  const vw = doc.defaultView?.innerWidth ?? 0;
  if (lit !== null) {
    const below = lit.bottom + 12;
    const above = lit.top - h - 12;
    const top = below + h <= vh ? below : above >= 0 ? above : vh - h - 24;
    note.style.top = `${String(Math.max(12, top))}px`;
    note.style.left = `${String(Math.max(12, Math.min(lit.left + 16, vw - w - 12)))}px`;
  } else {
    note.dataset["centred"] = "true";
  }
}
