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

/** The field typing belongs to while its panel has the keys (the
 *  assistant's line): marked `data-keyboard-home`, in the active slot. */
export function keyboardHome(doc: Document): HTMLElement | null {
  return doc.querySelector<HTMLElement>('.slot[data-role="active"] [data-keyboard-home]');
}

const typesText = (el: Element): boolean =>
  el instanceof HTMLInputElement ||
  el instanceof HTMLTextAreaElement ||
  (el instanceof HTMLElement && el.isContentEditable);

/**
 * Sends the caret back to the active panel's home field when it is
 * nowhere that types: on the page, or on a button or a turn inside that
 * panel. A click there used to leave it on the page, and every key after
 * it went to the bindings — acting on a listing the reader was not in.
 *
 * Not while text is selected, unless `typing`: the reader may be about to
 * copy it, and focusing the field would drop the selection.
 */
export function goHome(doc: Document, typing = false): boolean {
  const home = keyboardHome(doc);
  const active = doc.activeElement;
  if (home === null || active === home) {
    return false;
  }
  const stray =
    active === null ||
    active === doc.body ||
    (home.closest(".slot")?.contains(active) === true && !typesText(active));
  const selection = doc.getSelection();
  const selecting = selection !== null && !selection.isCollapsed;
  if (!stray || (selecting && !typing)) {
    return false;
  }
  home.focus();
  return true;
}

/** Takes the focus away from a field a modal surface does not own, and gives
 *  it back when nothing modal is left. */
export class FocusKeeper {
  private saved: HTMLElement | null = null;
  /** Something modal was up at the last paint. */
  modalUp = false;
  /** A mouse button is down on the page. */
  pressing = false;

  settle(modal: HTMLElement | null, doc: Document): void {
    const active = doc.activeElement;
    this.modalUp = modal !== null;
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
    // Not mid-press: a drag selecting a turn's text would lose it. The
    // release settles it instead (`main.ts`).
    if (!this.pressing) {
      goHome(doc);
    }
  }
}

/**
 * A field still holding the caret in a panel that no longer has the keys,
 * or null. Its keys belong to the host: kept by the field, the panel that
 * HAS the keys heard none of them (the arrows after a Tab out of the chat).
 */
export function strayField(target: EventTarget | null): HTMLElement | null {
  if (!(target instanceof HTMLElement) || !typesText(target)) {
    return null;
  }
  return target.closest(".slot") !== null && !stillHasTheKeys(target) ? target : null;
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
