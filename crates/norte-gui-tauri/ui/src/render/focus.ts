// Who holds the keyboard while something modal is up.
//
// Every key the host resolves arrives from the DOCUMENT's keydown, unless a
// text field outside it has focus: then the field's own handler runs first
// (the assistant's line, a terminal's input) and the field keeps the keys.
// So a dialog or a selector opened from the assistant got neither its
// letters nor its Enter — they went into the chat line, whose Enter is
// "apply the newest order" — and the reader had to reach for the mouse.

/** The modal surface on top, or `null`. `layers` in DOCUMENT order (the
 *  stacking order of this sheet), `dialogs` above them all. */
export function topModal(
  layers: readonly HTMLElement[],
  dialogs: HTMLElement,
): HTMLElement | null {
  if (dialogs.childElementCount > 0) {
    return dialogs;
  }
  let top: HTMLElement | null = null;
  for (const layer of layers) {
    if (layer.dataset["open"] === "true") {
      top = layer;
    }
  }
  return top;
}

/** Takes the focus away from a field a modal surface does not own, and gives
 *  it back when nothing modal is left. */
export class FocusKeeper {
  private saved: HTMLElement | null = null;

  settle(modal: HTMLElement | null, doc: Document): void {
    const active = doc.activeElement;
    if (modal !== null) {
      if (
        active instanceof HTMLElement &&
        active !== doc.body &&
        !modal.contains(active)
      ) {
        this.saved ??= active;
        active.blur();
      }
      return;
    }
    const saved = this.saved;
    this.saved = null;
    if (
      saved !== null &&
      saved.isConnected &&
      (active === null || active === doc.body) &&
      stillHasTheKeys(saved)
    ) {
      saved.focus();
    }
  }
}

/** A field inside a pane gets the keys back only if its pane is still the
 *  active one: the answer may have moved them to another pane. */
function stillHasTheKeys(el: HTMLElement): boolean {
  const slot = el.closest<HTMLElement>(".slot");
  return slot === null || slot.dataset["role"] === "active";
}

/** What Tab stops at inside a dialog, in order. */
export function focusables(box: HTMLElement): HTMLElement[] {
  return Array.from(
    box.querySelectorAll<HTMLElement>("input, button, select, textarea"),
  ).filter((el) => !(el as HTMLInputElement).disabled);
}

/** Tab (or Shift+Tab) inside a dialog: the next stop, wrapping around, so
 *  the focus never leaves it for the panes underneath. */
export function cycleFocus(box: HTMLElement, back: boolean, doc: Document): void {
  const stops = focusables(box);
  if (stops.length === 0) {
    return;
  }
  const at = stops.indexOf(doc.activeElement as HTMLElement);
  const next =
    at < 0
      ? back
        ? stops.length - 1
        : 0
      : (at + (back ? stops.length - 1 : 1)) % stops.length;
  stops[next]?.focus();
}
