// The painting, and ONLY the painting.
//
// What comes in is what the host projected; what goes out is DOM nodes and
// semantic actions. Nothing is sorted here, no size is formatted, no
// decision is made about whether a command is available, and no path is
// composed: all of that already arrived resolved (ADR 0066, decision D14).
//
// Two boundary rules hold on every line of this file: text is set with
// `textContent` — never HTML, because a file name is data — and dynamic
// style is set through CSSOM, because the CSP blocks the `style` attribute.

import type {
  BrowserSlotView,
  HostCatalog,
  PathEditView,
  SlotView,
  UiAction,
  ViewerView,
  ViewSnapshot,
  ProcessesSlotView,
  WindowVerb,
} from "./types";
import { MARK_RULER_SPANS } from "./types";
import {
  markRulerImage,
  revealInView,
  note,
  OVERSCAN,
  colVar,
  place,
  newRow,
  updateRow,
  badge,
  cutStart,
  unchanged,
  emptyNode,
  errorNode,
  statusNodes,
  taskNode,
  remoteOf,
  remoteIndicator,
} from "./render/dom";
import type { Send, SlotDom } from "./render/dom";
import { makeDraggable } from "./render/move";
import * as commandbar from "./render/commandbar";
import * as dialogs from "./render/dialogs";
import * as sync from "./render/sync";
import * as ai from "./render/ai";
import * as organize from "./render/organize";
import * as extensions from "./render/extensions";
import * as settings from "./render/settings";
import * as viewer from "./render/viewer";
import * as help from "./render/help";
import * as splash from "./render/splash";
import * as tour from "./render/tour";
import * as log from "./render/log";
import * as assistant from "./render/assistant";
import * as diskMap from "./render/diskmap";
import * as terminal from "./render/terminal";
import * as searchpanel from "./render/searchpanel";
import * as timeline from "./render/timeline";
import * as panelPlugin from "./render/panel";
import * as search from "./render/search";
import * as menus from "./render/menus";
import * as contextmenu from "./render/contextmenu";
import * as places from "./render/places";
import { FocusKeeper, topModal } from "./render/focus";

/**
 * How far apart two clicks can be and still count as ONE double click, in
 * ms. The desktop's own interval cannot be read from a webview; 400ms is
 * what GNOME and KDE use by default.
 */
const DOUBLE_CLICK_MS = 400;

/** Code points that end a line: LF, CR, NEL, LINE and PARAGRAPH SEPARATOR. */
const LINE_ENDS = new Set([0x0a, 0x0d, 0x85, 0x2028, 0x2029]);

/** `text` up to its first line break, as the terminal's paste keeps it. */
function firstLine(text: string): string {
  let end = 0;
  while (end < text.length && !LINE_ENDS.has(text.charCodeAt(end))) {
    end += 1;
  }
  return text.slice(0, end);
}

/** The pane's number (ADR 0204) at the head of its title, or none. Put
 *  back on every paint: the title repaints only when its path changes, and
 *  a renumbering changes no path. */
function paintPaneNumber(title: HTMLElement, n: number | undefined): void {
  let badge = title.querySelector<HTMLElement>(":scope > .slot-number");
  if (n === undefined) {
    badge?.remove();
    return;
  }
  if (badge === null) {
    badge = document.createElement("span");
    badge.className = "slot-number";
  }
  badge.textContent = String(n);
  badge.title = `@${String(n)}`;
  if (title.firstElementChild !== badge) {
    title.prepend(badge);
  }
}

/*
 * The members are public for TypeScript's sake because `render/*`'s
 * painters reach them through `this: Screen`; outside `src/render*` nobody
 * should touch them. The window's API is the one `main.ts` uses.
 */
export class Screen {
  readonly slots = new Map<number, SlotDom>();
  placementsKey = "";
  /** The slot ids of the last placement, in order: same ids = relayout. */
  placementIds = "";
  /** The dialog whose text field has already been seeded. */
  dialogPainted: number | null = null;
  /// The live text field of the dialog above, to REUSE it.
  dialogInput: HTMLInputElement | null = null;
  /** The LIVE nodes of a form-dialog, by field id (bridge 91).
   *
   *  The dialog box is rebuilt whole on every patch and every keystroke
   *  produces one. Reusing the node — instead of creating another and
   *  seeding it with what the host sent — is what keeps the masked
   *  PROJECTION from going back to the host as if it were what was typed,
   *  and it also keeps the caret. It is the same thing `dialogInput` does
   *  for the single-field dialog; with a dozen controls a map is needed. */
  dialogFields: Map<string, HTMLInputElement | HTMLButtonElement> = new Map();
  /**
   * Settings' search bar, kept between repaints.
   *
   * Every keystroke in the search box triggers a host patch, i.e. a repaint:
   * if the `<input>` were recreated, it would be destroyed on the first
   * character and the focus and the caret would go with it. It is this
   * window's third spot with the same bug — a dialog's field and the log's
   * filter were the other two — and the same cure: keep the node.
   */
  settingsBar: HTMLElement | null = null;
  /** The log's controls, kept between repaints (#326). */
  logControls: HTMLElement | null = null;
  /** The slot they belong to: a different slot, different controls. */
  logControlsSlot: number | null = null;
  /** The last thing the host was told about how many rows fit. */
  logRows: number | null = null;
  pendingLogRows: number | null = null;
  /// The help page that was painted, to keep its scroll.
  helpPainted: string | null = null;
  /// The last help-scroll request that was already applied (bridge 76).
  helpScrollSeq = 0;

  /**
   * `brief` mode's deadline, if one is armed.
   *
   * On the class and not the module: two `Screen`s in the same process —
   * both test files mount their own — would share a timer and step on each
   * other. And it is armed ONCE per appearance, not on every repaint: the
   * host sends the whole view on every patch, and re-arming it on each one
   * turned "1.2 seconds" into "1.2 seconds after the last patch", which
   * during startup is exactly when they keep arriving nonstop.
   */
  splashDeadline: ReturnType<typeof setTimeout> | null = null;

  /** The splash screen is already up: its deadline, if there was one, is already running. */
  splashShown = false;
  /// The `blob:` of the image being shown, to REVOKE it.
  ///
  /// An object URL that is not revoked is a buffer held for as long as the
  /// document lives. The revocation goes in the same place as the closing,
  /// not in a `finally` a future refactor could drop (ADR 0069).
  imageUrl: string | null = null;
  /// Which image was requested, so as not to request the same one twice nor
  /// paint the previous one over the current viewer.
  imageKey: string | null = null;
  /// The viewer that is on screen and the window size it was painted with.
  /// Every patch repaints the whole screen, and the viewer used to be
  /// rebuilt with every one — an advancing task, a notice — and on top of
  /// that it forced a reflow to measure its body. The session replaces
  /// `viewer` with a different object when it changes, so the SAME object is
  /// the same viewer.
  viewerPainted: { viewer: ViewerView; signature: string } | null = null;
  /// Which object each overlay was last painted with, and with what window
  /// size and cell size (`paint`).
  paintedLayers = new Map<string, unknown>();
  layersSignature = "";
  /** The last `cell()` and the root's inline style it was measured under
   *  (#400): the theme and the font settings write the cell variables there. */
  cellMeasured: { key: string; cell: { w: number; h: number } } | null = null;
  /** The viewer lines already declared. */
  viewerRows = 0;
  /** The viewer body columns the host already knows. */
  viewerCols = 0;
  /** Help is open with the BODY focused. */
  helpBodyFocused = false;
  pendingRange = new Map<number, number>();
  /** The height the menu bar is reserving, already in CSS. */
  menuBarHeight: string | null = null;
  /** The same for the panel bar (#324). */
  panelBarHeight: string | null = null;
  /** The command bar's reserved height, as last set on the root. */
  commandBarHeight: string | null = null;
  /** And the width it reserves when it is the activity bar (bridge 84). */
  activityWidth: string | null = null;
  /** The last frame painted: what gets repainted when something local changes. */
  lastView: ViewSnapshot | null = null;
  /** Local notice for a command rejected at the boundary (`rejected`). */
  rejection: string | null = null;
  /** The last click on a row, to count the double click here instead of
   *  depending on the engine's `dblclick` event (see a row's `mousedown`).
   *  `null` = none pending a match. */
  lastClick: { slot: number; key: number; at: number } | null = null;
  /** The reservation changed: the host has to hear the new height. */
  viewportDirty = false;
  /** Keeps a field under a modal surface from eating its keys. */
  readonly focusKeeper = new FocusKeeper();

  constructor(
    readonly root: HTMLElement,
    readonly menuRoot: HTMLElement,
    readonly panelBarRoot: HTMLElement,
    readonly whichKeyRoot: HTMLElement,
    readonly helpRoot: HTMLElement,
    readonly settingsRoot: HTMLElement,
    readonly extensionsRoot: HTMLElement,
    readonly themeRoot: HTMLElement,
    readonly pickerRoot: HTMLElement,
    readonly profilesRoot: HTMLElement,
    readonly layoutsRoot: HTMLElement,
    readonly columnsRoot: HTMLElement,
    readonly searchRoot: HTMLElement,
    readonly compareRoot: HTMLElement,
    readonly syncRoot: HTMLElement,
    readonly agentsRoot: HTMLElement,
    readonly pluginOutputRoot: HTMLElement,
    readonly programOutputRoot: HTMLElement,
    readonly viewerRoot: HTMLElement,
    readonly dialogsRoot: HTMLElement,
    readonly aiRenameRoot: HTMLElement,
    readonly organizeRoot: HTMLElement,
    readonly splashRoot: HTMLElement,
    readonly gotoRoot: HTMLElement,
    readonly catalog: HostCatalog,
    readonly send: Send,
    /**
     * Fetches the open image's bytes. No path: the renderer does not name
     * files, it is served the one the host decided to open (ADR 0069).
     */
    readonly fetchImage: () => Promise<ArrayBuffer> = () =>
      Promise.resolve(new ArrayBuffer(0)),
    /** The window's own title bar (ADR 0136): what it asks the window for. */
    readonly windowControl: (verb: WindowVerb) => void = () => undefined,
  ) {
    // A press on an overlay's VEIL — the root itself, outside its box — is
    // a click outside the popup (bridge 112). The host decides whether the
    // one in front is light enough to close; a question stays.
    const veils = [
      helpRoot,
      settingsRoot,
      extensionsRoot,
      themeRoot,
      pickerRoot,
      profilesRoot,
      layoutsRoot,
      columnsRoot,
      searchRoot,
      compareRoot,
      syncRoot,
      agentsRoot,
      pluginOutputRoot,
      programOutputRoot,
      dialogsRoot,
      aiRenameRoot,
      organizeRoot,
      gotoRoot,
    ];
    for (const veil of veils) {
      veil.addEventListener("pointerdown", (e: PointerEvent) => {
        if (e.target === veil && e.button === 0) {
          send({ action: "overlay_dismiss" });
        }
      });
    }
  }

  /**
   * Did what the menu bar reserves change since it was last asked? A
   * consuming query: whoever calls it declares the height again.
   */
  takeViewportDirty(): boolean {
    const dirty = this.viewportDirty;
    this.viewportDirty = false;
    return dirty;
  }

  /** A Fluent key's text, translated IN RUST. The key itself, if it is missing. */
  t(key: string): string {
    return this.catalog.strings[key] ?? key;
  }

  /**
   * A command the host rejected at the boundary (does not deserialize,
   * broken contract): it never reached its mailbox, so no host state can
   * account for it. Painted here, on the status bar, until the first
   * accepted command. The error's detail goes to the console: it is text
   * from the other end, and the bar says which command and that it was not
   * understood.
   */
  rejected(action: UiAction, error: unknown): void {
    console.error("the host did not accept the action:", action.action, error);
    this.rejection = `${this.t("gui-msg-action-rejected")}: ${action.action}`;
    this.repaintStatus();
  }

  /** An accepted command withdraws the notice; says whether there was one. */
  accepted(): boolean {
    if (this.rejection === null) {
      return false;
    }
    this.rejection = null;
    this.repaintStatus();
    return true;
  }

  /** Repaints the status slot with the last frame, if there is one. */
  repaintStatus(): void {
    if (this.lastView !== null) {
      this.paint(this.lastView);
    }
  }

  /** A layout cell's size, in real pixels. */
  cell(): { w: number; h: number } {
    // `getComputedStyle` after DOM changes forces a style recalculation, and
    // this ran several times per paint. The variables only move when the
    // root's inline style does.
    const key = document.documentElement.style.cssText;
    if (this.cellMeasured?.key === key) {
      return this.cellMeasured.cell;
    }
    const cs = getComputedStyle(document.documentElement);
    const cell = {
      w: Number.parseFloat(cs.getPropertyValue("--cell-w")) || 8,
      h: Number.parseFloat(cs.getPropertyValue("--cell-h")) || 22,
    };
    this.cellMeasured = { key, cell };
    return cell;
  }

  paint(view: ViewSnapshot): void {
    this.lastView = view;
    const cell = this.cell();
    const key = view.layout.placements
      .map((p) => `${p.slot_id}:${p.x},${p.y},${p.width},${p.height}`)
      .join("|");
    if (key !== this.placementsKey) {
      // The SAME slots in other places — a border dragged, the window
      // resized — are moved, not rebuilt: rebuilding dropped every listing's
      // rows, listeners and controls on each step of a drag.
      const ids = view.layout.placements.map((p) => p.slot_id).join(",");
      if (
        ids === this.placementIds &&
        this.slots.size === view.layout.placements.length
      ) {
        this.relayout(view, cell);
      } else {
        this.rebuild(view, cell);
      }
      this.placementsKey = key;
      this.placementIds = ids;
    }
    // Whether the role EXISTS and whether it gets MARKED are two questions.
    // The second arrives COMPUTED from the host (`layout.mark_target`): it
    // is decided by the shared crate, and counting it here would repeat in
    // TypeScript a number that already lives in Rust — the same decision in
    // two places.
    const markTarget = view.layout.mark_target ?? false;
    const numbers = new Map(view.layout.pane_numbers ?? []);
    for (const p of view.layout.placements) {
      const dom = this.slots.get(p.slot_id);
      const slot = view.slots.find((s) => s.slot_id === p.slot_id);
      if (dom === undefined || slot === undefined) {
        continue;
      }
      const role = p.role === "target" && !markTarget ? null : p.role;
      dom.root.dataset["role"] = role ?? "";
      dom.root.setAttribute("aria-current", p.role === "active" ? "true" : "false");
      this.paintTabs(
        dom,
        view.layout.tabs.find((g) => g.slot_id === p.slot_id),
      );
      this.paintSlot(dom, slot, view, cell);
      paintPaneNumber(dom.title, numbers.get(p.slot_id));
    }
    this.paintMenu(view.menu, view.layout_buttons ?? []);
    this.paintPanelBar(view.panel_bar);
    // The overlays, each ONLY if its data changed. Every patch repaints the
    // whole screen and all of them used to rebuild their DOM on every one:
    // with help or settings open, an advancing task redid the dialog several
    // times a second. The session replaces an overlay's object when its
    // change arrives, so the SAME object is the same overlay; and a window
    // or cell size change repaints all of them, because several measure what
    // fits.
    const signature = `${String(window.innerWidth)}x${String(window.innerHeight)}|${String(cell.w)}x${String(cell.h)}`;
    if (signature !== this.layersSignature) {
      this.layersSignature = signature;
      this.paintedLayers.clear();
    }
    const layer = <T>(key: string, value: T, painter: (v: T) => void): void => {
      if (this.paintedLayers.has(key) && this.paintedLayers.get(key) === value) {
        return;
      }
      this.paintedLayers.set(key, value);
      painter.call(this, value);
    };
    layer("goto", view.goto ?? null, this.paintGoto);
    layer("wizard", view.wizard ?? null, this.paintWizard);
    // Not a cached layer: the lit area follows the listings as they are
    // resized or reflowed, so the tour repaints with every frame.
    this.paintTour(view.tour ?? null);
    layer("whichkey", view.whichkey, this.paintWhichKey);
    layer("help", view.help, this.paintHelp);
    layer("settings", view.settings, this.paintSettings);
    layer("extensions", view.extensions, this.paintExtensions);
    layer("agents", view.agents, this.paintAgents);
    layer("plugin_output", view.plugin_output, this.paintPluginOutput);
    layer("program_output", view.program_output, this.paintProgramOutput);
    layer("theme", view.theme, this.paintTheme);
    layer("picker", view.picker, this.paintPicker);
    layer("profiles", view.profiles, this.paintProfiles);
    layer("layouts", view.layouts, this.paintLayouts);
    layer("columns", view.columns, this.paintColumns);
    layer("search", view.search, this.paintSearch);
    layer("compare", view.compare, this.paintCompare);
    layer("sync", view.sync, this.paintSync);
    this.paintViewer(view.viewer);
    layer("ai_rename", view.ai_rename, this.paintAiRename);
    layer("organize", view.organize, this.paintOrganize);
    layer("context_menu", view.context_menu ?? null, this.paintContextMenu);
    layer("command_bar", view.command_bar ?? null, this.paintCommandBar);
    layer("dialogs", view.dialogs, this.paintDialogs);
    // THE LAST ONE: the splash screen goes in front of everything else, and
    // on this sheet stacking is document order.
    this.paintSplash(view.splash ?? null);
    // With something modal up, a field outside it lets go of the keys, and
    // gets them back when it closes (`render/focus.ts`).
    this.focusKeeper.settle(
      topModal(
        [
          this.menuRoot,
          this.gotoRoot,
          this.viewerRoot,
          this.pluginOutputRoot,
          this.programOutputRoot,
          this.settingsRoot,
          this.agentsRoot,
          this.extensionsRoot,
          this.themeRoot,
          this.pickerRoot,
          this.profilesRoot,
          this.layoutsRoot,
          this.columnsRoot,
          this.searchRoot,
          this.compareRoot,
          this.syncRoot,
          this.aiRenameRoot,
          this.organizeRoot,
          this.helpRoot,
          // The tour keeps the keys too: Enter must not reach the assistant's
          // line through `goHome`.
          ...tour.tourLayer(this.root.ownerDocument),
        ],
        this.dialogsRoot,
      ),
      document,
    );
  }

  /** In `render/menus.ts`. */
  readonly paintPanelBar = menus.paintPanelBar;

  /** In `render/menus.ts`. */
  readonly paintMenu = menus.paintMenu;

  /** In `render/contextmenu.ts`. */
  readonly paintContextMenu = contextmenu.paintContextMenu;

  /** In `render/commandbar.ts`. */
  readonly paintCommandBar = commandbar.paintCommandBar;

  /** In `render/menus.ts`. */
  readonly paintGoto = menus.paintGoto;
  readonly paintWizard = menus.paintWizard;

  /** In `render/tour.ts`. */
  readonly paintTour = tour.paintTour;

  /** In `render/menus.ts`. */
  readonly paintWhichKey = menus.paintWhichKey;

  /** In `render/splash.ts`. */
  readonly paintSplash = splash.paintSplash;

  /** In `render/help.ts`. */
  readonly paintHelp = help.paintHelp;

  /** In `render/help.ts`. */
  readonly scrollHelp = help.scrollHelp;

  /** In `render/help.ts`. */
  readonly helpSidebar = help.helpSidebar;

  /** In `render/help.ts`. */
  readonly helpBody = help.helpBody;

  /** In `render/help.ts`. */
  readonly helpRail = help.helpRail;

  /** In `render/help.ts`. */
  readonly helpBlock = help.helpBlock;

  /** In `render/help.ts`. */
  readonly helpSpan = help.helpSpan;

  /** In `render/settings.ts`. */
  readonly paintSettings = settings.paintSettings;

  /** In `render/extensions.ts`. */
  readonly paintExtensions = extensions.paintExtensions;

  /** In `render/extensions.ts`. */
  readonly extensionDetail = extensions.extensionDetail;

  /** In `render/extensions.ts`. */
  readonly extensionPaneHead = extensions.extensionPaneHead;

  /** In `render/extensions.ts`. */
  readonly extensionCommands = extensions.extensionCommands;

  /** In `render/extensions.ts`. */
  readonly paintAgents = extensions.paintAgents;

  /** In `render/extensions.ts`. */
  readonly paintPluginOutput = extensions.paintPluginOutput;

  /** In `render/extensions.ts`. */
  readonly paintProgramOutput = extensions.paintProgramOutput;

  /** In `render/settings.ts`. */
  readonly paintTheme = settings.paintTheme;

  /** In `render/sync.ts`. */
  readonly paintSync = sync.paintSync;

  /** In `render/sync.ts`. */
  readonly syncStep = sync.syncStep;

  /** In `render/sync.ts`. */
  readonly paintCompare = sync.paintCompare;

  /** In `render/sync.ts`. */
  readonly compareFace = sync.compareFace;

  /** In `render/search.ts`. */
  readonly paintSearch = search.paintSearch;

  /** In `render/settings.ts`. */
  readonly paintColumns = settings.paintColumns;

  /** In `render/settings.ts`. */
  readonly paintProfiles = settings.paintProfiles;

  /** In `render/settings.ts`. */
  readonly paintLayouts = settings.paintLayouts;

  /** In `render/settings.ts`. */
  readonly paintPicker = settings.paintPicker;

  /** In `render/settings.ts`. */
  readonly settingsRow = settings.settingsRow;

  /** In `render/viewer.ts`. */
  readonly paintViewer = viewer.paintViewer;

  /** In `render/viewer.ts`. */
  readonly releaseImage = viewer.releaseImage;

  /** In `render/viewer.ts`. */
  readonly paintImage = viewer.paintImage;

  /** The `<img>` with its size declared, so it does not jump on load. */
  imageNode(
    url: string,
    img: { format: string; width: number; height: number },
    zoom = 100,
  ): HTMLElement {
    const el = document.createElement("img");
    el.className = "viewer-image";
    el.src = url;
    // The DECLARED size, which the host already compared against the
    // budget: without it the box jumps when the image loads.
    el.width = img.width;
    el.height = img.height;
    el.alt = img.format;
    // The ZOOM (bridge 80). It is a percentage of the FITTED size, and
    // fitted is decided by the sheet (`max-width/max-height: 100%`), so here
    // only the cap is multiplied: `--zoom: 1.5` lets the image reach 150% of
    // the slot, and the slot takes care of letting it overflow and scroll.
    //
    // As a variable and not as `transform: scale()`: scaling leaves the slot
    // believing the image still measures what it used to, so no scrollbar
    // appears and whatever spills out is unreachable.
    el.style.setProperty("--zoom", String(zoom / 100));
    if (zoom <= 100) {
      return el;
    }
    // Enlarged, the image does not fit, and without a box that overflows,
    // whatever spills out is nowhere. The box only exists when needed: at
    // fitted size it is one more node between the slot and the picture.
    const box = document.createElement("div");
    box.className = "viewer-image-box";
    box.append(el);
    return box;
  }

  /**
   * The GRIPS on the borders between neighboring slots.
   *
   * Rebuilt with the layout, not on every frame: as long as the layout does
   * not change, the border is where it was. And they come from the SAME
   * `placements` that positions the slots — two calculations of where a
   * border is are a border grabbed in one place and moved from another.
   *
   * What gets sent is the POINTER's position in cells, not a size: which
   * pair splits and how much each gets is decided by the host, which is the
   * one that has the layout and the minimums (ADR 0069).
   */
  buildHandles(view: ViewSnapshot, cell: { w: number; h: number }): void {
    /** How much of each side of the border can be grabbed, in pixels. */
    const GRIP = 6;
    for (const a of view.layout.placements) {
      for (const b of view.layout.placements) {
        const vertical =
          b.x === a.x + a.width && b.y < a.y + a.height && a.y < b.y + b.height;
        const horizontal =
          b.y === a.y + a.height && b.x < a.x + a.width && a.x < b.x + b.width;
        if (!vertical && !horizontal) {
          continue;
        }
        const el = document.createElement("div");
        el.className = vertical ? "resize-handle col" : "resize-handle row";
        if (vertical) {
          el.style.setProperty("left", `${(a.x + a.width) * cell.w - GRIP / 2}px`);
          el.style.setProperty("top", `${Math.max(a.y, b.y) * cell.h}px`);
          el.style.setProperty("width", `${GRIP}px`);
          el.style.setProperty(
            "height",
            `${(Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y)) * cell.h}px`,
          );
        } else {
          el.style.setProperty("top", `${(a.y + a.height) * cell.h - GRIP / 2}px`);
          el.style.setProperty("left", `${Math.max(a.x, b.x) * cell.w}px`);
          el.style.setProperty("height", `${GRIP}px`);
          el.style.setProperty(
            "width",
            `${(Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x)) * cell.w}px`,
          );
        }
        const slot = a.slot_id;
        el.addEventListener("pointerdown", (e: PointerEvent) => {
          e.preventDefault();
          this.dragBorder(slot, vertical, cell);
        });
        this.root.append(el);
      }
    }
  }

  /**
   * A border's drag, from the moment it is grabbed until it is released.
   *
   * Through `window` and NOT through pointer capture on the grip: every
   * step of the drag changes the layout, every layout change rebuilds the
   * slots and the grips (`rebuild`), and the grabbed grip disappeared along
   * with its capture after the FIRST step — the border moved one cell, or
   * none, and stayed there. The slot is named by id, which survives any
   * rebuild.
   */
  dragBorder(slot: number, vertical: boolean, cell: { w: number; h: number }): void {
    const root = document.documentElement;
    root.dataset["dragging"] = vertical ? "border-col" : "border-row";
    let last = Number.NaN;
    const move = (e: PointerEvent): void => {
      // Against the board's ORIGIN, not the window. `#screen` gets pushed
      // down by whatever the menu bar and the panel bar measure
      // (`margin-top`), so a raw `clientY` gave the host one row too many
      // for every row of chrome: the border jumped the moment you started
      // dragging it.
      const origin = this.root.getBoundingClientRect();
      const cells = vertical
        ? Math.round((e.clientX - origin.left) / cell.w)
        : Math.round((e.clientY - origin.top) / cell.h);
      // One command per CELL, not per pixel: the host cannot tell the
      // difference and the bridge does not fill up with duplicates.
      if (cells === last) {
        return;
      }
      last = cells;
      // Which border: a slot with neighbors right AND below has two.
      const axis = vertical ? "col" : "row";
      this.send({ action: "resize_slot", slot_id: slot, cells, axis });
    };
    const release = (): void => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", release);
      window.removeEventListener("pointercancel", release);
      delete root.dataset["dragging"];
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", release);
  }

  /** Moves the existing slots to their new places and redraws the grips. */
  relayout(view: ViewSnapshot, cell: { w: number; h: number }): void {
    for (const p of view.layout.placements) {
      const dom = this.slots.get(p.slot_id);
      if (dom === undefined) {
        continue;
      }
      place(dom.root, p, cell);
      // Its size changed: a panel that measures its slot repaints.
      delete dom.painted;
    }
    for (const grip of this.root.querySelectorAll(":scope > .resize-handle")) {
      grip.remove();
    }
    this.buildHandles(view, cell);
  }

  rebuild(view: ViewSnapshot, cell: { w: number; h: number }): void {
    this.root.replaceChildren();
    this.slots.clear();
    for (const p of view.layout.placements) {
      const el = document.createElement("section");
      el.className = "slot";
      el.setAttribute("role", "group");
      // Who this slot is, in the DOM. Without this the only way to find it
      // was its POSITION among siblings, an implicit correspondence between
      // `placements`'s order and the DOM's.
      el.dataset["slotId"] = String(p.slot_id);
      place(el, p, cell);
      // The TAB bar goes above the title: it is what says what is behind
      // what is being painted.
      const tabs = document.createElement("div");
      tabs.className = "slot-tabs";
      tabs.dataset["open"] = "false";
      const title = document.createElement("header");
      title.className = "slot-title";
      const header = document.createElement("div");
      header.className = "slot-columns";
      header.setAttribute("role", "row");
      const scroller = document.createElement("div");
      scroller.className = "scroller";
      const canvas = document.createElement("div");
      canvas.className = "canvas";
      scroller.append(canvas);
      // The footer under the listing: counts, marked and free space, already
      // worded in Rust. Empty = `[ui] pane_footer` is off, and it takes no
      // space.
      const footer = document.createElement("footer");
      footer.className = "slot-footer";
      footer.hidden = true;
      // The header's actions, VS Code's `×` on hover: a SIBLING over the
      // title's right end, because every painter replaces the title's
      // content. Not on the status and tasks strips (CSS), nor over a tab
      // strip, which carries its own `×`.
      const actions = document.createElement("div");
      actions.className = "slot-actions";
      const close = document.createElement("button");
      close.type = "button";
      close.className = "slot-close";
      close.textContent = "×";
      close.title = this.t("menu-item-layout-close-slot");
      close.setAttribute("aria-label", close.title);
      close.addEventListener("pointerdown", (e) => {
        e.stopPropagation();
      });
      close.addEventListener("click", (e) => {
        e.stopPropagation();
        this.send({ action: "tab_action", slot_id: p.slot_id, verb: "close" });
      });
      actions.append(close);
      // AFTER the title: `.slot-tabs + .slot-title` is an adjacent-sibling
      // rule.
      el.append(tabs, title, actions, header, scroller, footer);
      this.root.append(el);
      const busy = document.createElement("p");
      busy.className = "slot-busy";
      busy.hidden = true;
      const dom: SlotDom = {
        root: el,
        tabs,
        title,
        header,
        scroller,
        canvas,
        footer,
        busy,
        rows: new Map(),
        lastRange: null,
        generation: 0,
      };
      this.slots.set(p.slot_id, dom);
      this.wire(p.slot_id, dom);
    }
    // The grips, AFTER the slots, and that is why last.
    //
    // This stylesheet does not use `z-index` anywhere on purpose — it says
    // so itself in the menu's veil — so stacking is decided by document
    // ORDER. They used to be built first, and since a slot is also
    // `absolute`, every panel covered them: `pointerdown` never reached
    // them and resizing with the mouse did not work. A transparent
    // six-pixel grip under a panel is not a grip.
    this.buildHandles(view, cell);
  }

  wire(slotId: number, dom: SlotDom): void {
    // Clicking ANY part of a panel focuses it: the header, the gap under the
    // last row, the border. It used to be only on the rows, so a panel with
    // none — or a click on its title — painted with another one's border.
    //
    // In CAPTURE so focus travels before whatever the specific click does
    // (sorting, selecting): it is the order the host already sees from the
    // keyboard.
    dom.root.addEventListener(
      "mousedown",
      () => {
        if (dom.root.dataset["role"] !== "active") {
          this.send({ action: "focus_slot", slot_id: slotId });
        }
      },
      true,
    );
    // The mouse's SIDE buttons are back and forward in navigation history
    // (spec 2026-09-15 D1), every desktop manager's convention. On
    // `mouseup`, because the capturing `mousedown` above has already
    // focused the panel and the host only accepts the active slot's trail;
    // and with `preventDefault`, so the webview does not mistake them for
    // page navigation.
    // Dragging the panel by its TITLE moves it (ADR 0138).
    makeDraggable(this, dom.title, slotId);
    dom.root.addEventListener("mouseup", (e) => {
      if (e.button !== 3 && e.button !== 4) {
        return;
      }
      e.preventDefault();
      this.send({ action: "history", slot_id: slotId, back: e.button === 3 });
    });
    // A right click is a menu (below), never a sort or a column drag.
    dom.header.addEventListener("mousedown", (e) => {
      if (e.button !== 0) {
        return;
      }
      const target = e.target;
      if (!(target instanceof Element)) {
        return;
      }
      // The grip comes BEFORE sorting: it is inside the header that sorts,
      // and a drag is not a click.
      const grip = target.closest(".col-grip");
      if (grip instanceof HTMLElement) {
        e.preventDefault();
        this.dragColumn(slotId, dom, grip, e);
        return;
      }
      const col = target.closest('[data-sortable="true"]');
      if (!(col instanceof HTMLElement)) {
        return;
      }
      const id = col.dataset["column"];
      if (id === undefined) {
        return;
      }
      e.preventDefault();
      // What a click on the SAME column does — reverse — is decided by the
      // host.
      this.send({ action: "sort_by", slot_id: slotId, column: id });
    });
    dom.scroller.addEventListener("scroll", () => {
      this.scheduleRange(slotId, dom);
    });
    // The right click (the context menu, below) must not select or count as
    // half a double click; the side buttons are handled on `mouseup`.
    dom.header.addEventListener("contextmenu", (e) => {
      // A keyboard-triggered `contextmenu` reports button 0: the host opens
      // the keyboard menu from its own key, so ignore it here.
      if (e.button !== 2 || !(e.target instanceof Element)) {
        return;
      }
      const column = e.target.closest<HTMLElement>("[data-column]")?.dataset["column"];
      if (column === undefined) {
        return;
      }
      this.send({
        action: "context_menu_header",
        slot_id: slotId,
        column,
        x: Math.round(e.clientX),
        y: Math.round(e.clientY),
      });
    });
    dom.scroller.addEventListener("contextmenu", (e) => {
      // Only a LISTING's scroller: the places bar and the tree live in this
      // same element and ask for their own menus.
      if (dom.root.dataset["kind"] !== "browser") {
        return;
      }
      if (e.button !== 2 || !(e.target instanceof Element)) {
        return;
      }
      const x = Math.round(e.clientX);
      const y = Math.round(e.clientY);
      const rowEl = e.target.closest<HTMLElement>(".row");
      const key = Number(rowEl?.dataset["key"]);
      if (rowEl === null || Number.isNaN(key)) {
        this.send({ action: "context_menu_empty", slot_id: slotId, x, y });
        return;
      }
      this.send({
        action: "context_menu_row",
        slot_id: slotId,
        key,
        generation: dom.generation,
        x,
        y,
      });
    });
    dom.scroller.addEventListener("mousedown", (e) => {
      if (e.button !== 0) {
        return;
      }
      const target = e.target;
      if (!(target instanceof Element)) {
        return;
      }
      const rowEl = target.closest(".row");
      if (!(rowEl instanceof HTMLElement)) {
        return;
      }
      const rowKey = Number(rowEl.dataset["key"]);
      if (Number.isNaN(rowKey)) {
        return;
      }
      e.preventDefault();
      // The focus was already sent by the whole panel's capturing listener.
      // The mark checkbox toggles the mark with no modifier: it is the same
      // as Ctrl+click, said with the mouse alone.
      if (target.closest(".row-check") !== null) {
        this.send({
          action: "toggle_mark",
          slot_id: slotId,
          key: rowKey,
          generation: dom.generation,
        });
        return;
      }
      if (e.shiftKey) {
        // The range is marked by the HOST: what is included and what is not
        // — `..`, for instance — is a shared selection rule, not the
        // renderer's.
        const from = this.cursorOf(slotId);
        if (from !== null) {
          this.send({
            action: "mark_range",
            slot_id: slotId,
            from,
            to: rowKey,
            generation: dom.generation,
          });
          return;
        }
      }
      if (e.ctrlKey || e.metaKey) {
        this.send({
          action: "toggle_mark",
          slot_id: slotId,
          key: rowKey,
          generation: dom.generation,
        });
        return;
      }
      this.send({
        action: "select_row",
        slot_id: slotId,
        key: rowKey,
        generation: dom.generation,
      });
      this.armDragOut(slotId, rowKey, dom.generation, e);
      // The DOUBLE click is counted HERE, and the engine's `dblclick` event
      // is not listened to: that event is the only door through which a
      // directory used to be entered with the mouse, and it depends on how
      // the webview interprets a sequence of clicks on a row that also
      // repaints in between. Two `mousedown`s on the SAME row within
      // `DOUBLE_CLICK_MS` are a double click, whether the engine says so or
      // not; it is the same thing the terminal does, which also counts them
      // itself.
      //
      // Placed after `select_row` on purpose: the cursor stays where the
      // double click happened, and the host receives the two actions in
      // order.
      const now = Date.now();
      const previous = this.lastClick;
      this.lastClick = { slot: slotId, key: rowKey, at: now };
      if (
        previous !== null &&
        previous.slot === slotId &&
        previous.key === rowKey &&
        now - previous.at <= DOUBLE_CLICK_MS
      ) {
        // A burst's third click does not activate again.
        this.lastClick = null;
        this.send({
          action: "activate",
          slot_id: slotId,
          key: rowKey,
          generation: dom.generation,
        });
      }
    });
  }

  /**
   * A pressed row that the pointer leaves with the button held becomes a
   * drag OUT of the window (bridge 124, ADR 0196): `drag_out` names the
   * row, and the host decides what travels and asks the process for the
   * native drag. Under the threshold it is still a click; releasing first
   * disarms it.
   */
  armDragOut(slotId: number, key: number, generation: number, down: MouseEvent): void {
    const THRESHOLD_PX = 6;
    const stop = (): void => {
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", stop);
    };
    const onMove = (m: MouseEvent): void => {
      if ((m.buttons & 1) === 0) {
        stop();
        return;
      }
      if (Math.hypot(m.clientX - down.clientX, m.clientY - down.clientY) < THRESHOLD_PX) {
        return;
      }
      stop();
      // A drag is not the second half of a double click.
      this.lastClick = null;
      this.send({ action: "drag_out", slot_id: slotId, key, generation });
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", stop);
  }

  /**
   * Drags the edge that opens a column (bridge 64).
   *
   * While it lasts, only the width variable on the slot's root moves: the
   * header and the cells read it and nothing gets repainted. On release,
   * the width in CELLS — rounded over `--cell-w` — goes to the host, which
   * bounds it, saves it in `[ui.columns] spec.width` and returns every
   * slot's header. The mouse is captured on the document: a fast drag
   * leaves the grip on the very first move. A release without movement
   * writes nothing, as in the TUI: rounding alone would save a new width.
   */
  dragColumn(slotId: number, dom: SlotDom, grip: HTMLElement, start: MouseEvent): void {
    const id = grip.dataset["grip"];
    const col = grip.parentElement;
    if (id === undefined || col === null) {
      return;
    }
    const v = colVar(id);
    const cellW = this.cell().w;
    const start_ = col.getBoundingClientRect().width;
    const x0 = start.clientX;
    let width = start_;
    let moved = false;
    col.dataset["resizing"] = "true";
    const doc = dom.root.ownerDocument;
    const move = (e: MouseEvent): void => {
      moved ||= e.clientX !== x0;
      // The grip is the LEFT edge and the name absorbs the difference, so
      // the column's right end stays put: moving left widens it.
      width = Math.max(cellW, start_ - (e.clientX - x0));
      dom.root.style.setProperty(v, `${String(width)}px`);
    };
    const release = (): void => {
      doc.removeEventListener("mousemove", move);
      doc.removeEventListener("mouseup", release);
      delete col.dataset["resizing"];
      if (!moved) {
        return;
      }
      const cells = Math.max(1, Math.round(width / cellW));
      this.send({ action: "resize_column", slot_id: slotId, column: id, cells });
    };
    doc.addEventListener("mousemove", move);
    doc.addEventListener("mouseup", release);
  }

  cursorOf(slotId: number): number | null {
    const dom = this.slots.get(slotId);
    if (dom === undefined) {
      return null;
    }
    for (const [key, el] of dom.rows) {
      if (el.getAttribute("aria-selected") === "true") {
        return key;
      }
    }
    return null;
  }

  /** The scroll is painted by the renderer; the only thing that crosses is which rows are needed. */
  scheduleRange(slotId: number, dom: SlotDom): void {
    const pending = this.pendingRange.get(slotId);
    if (pending !== undefined) {
      return;
    }
    const handle = requestAnimationFrame(() => {
      this.pendingRange.delete(slotId);
      const { h } = this.cell();
      const first = Math.max(0, Math.floor(dom.scroller.scrollTop / h) - OVERSCAN);
      const count = Math.ceil(dom.scroller.clientHeight / h) + OVERSCAN * 2;
      if (dom.lastRange?.first === first && dom.lastRange.count === count) {
        return;
      }
      dom.lastRange = { first, count };
      this.send({ action: "set_visible_range", slot_id: slotId, first, count });
    });
    this.pendingRange.set(slotId, handle);
  }

  /** In `render/menus.ts`. */
  readonly paintTabs = menus.paintTabs;

  paintSlot(
    dom: SlotDom,
    slot: SlotView,
    view: ViewSnapshot,
    cell: { w: number; h: number },
  ): void {
    // The KIND on the slot, for the stylesheet: the status bar and the task
    // strip are a ROW, with no title nor frame — with the title on top, the
    // whole row got eaten by the title and the bar was not visible
    // (2026-09-21 capture).
    dom.root.dataset["kind"] = slot.kind === "unsupported" ? slot.kind_name : slot.kind;
    // #400: every update repainted every panel, rebuilding the log, the
    // sheet, the tree… with `replaceChildren` while only a listing moved.
    // Not for the listing nor the processes panel: the session mutates
    // those in place, and the processes panel paints the board, not itself.
    if (
      slot.kind !== "browser" &&
      slot.kind !== "processes" &&
      slot.kind !== "unsupported"
    ) {
      // The ROLE too: the painters move the caret in or out with it, and a
      // Tab changes only the layout — the slot arrives as the same object.
      const size = `${dom.root.dataset["role"] ?? ""}|${String(window.innerWidth)}x${String(window.innerHeight)}|${String(cell.w)}x${String(cell.h)}`;
      if (dom.painted?.slot === slot && dom.painted.size === size) {
        return;
      }
      dom.painted = { slot, size };
    }
    // A LISTING is mutated in place by the session, which bumps its `rev`
    // when it does: same object, same `rev`, same sizes and stripes = a
    // listing nothing touched, skipped whole. Every patch — a task's
    // progress, the terminal, the other pane — used to walk every listing's
    // visible rows.
    if (slot.kind === "browser") {
      const size = `${String(slot.rev ?? 0)}|${String(window.innerWidth)}x${String(window.innerHeight)}|${String(cell.w)}x${String(cell.h)}|${String(view.row_stripes ?? false)}`;
      if (dom.painted?.slot === slot && dom.painted.size === size) {
        return;
      }
      dom.painted = { slot, size };
    }
    if (slot.kind === "places") {
      this.paintPlaces(dom, slot);
      return;
    }
    if (slot.kind === "tree") {
      this.paintTree(dom, slot);
      return;
    }
    if (slot.kind === "metadata") {
      this.paintMetadata(dom, slot);
      return;
    }
    if (slot.kind === "preview") {
      this.paintPreview(dom, slot);
      return;
    }
    if (slot.kind === "processes") {
      this.paintProcesses(dom, slot, view);
      return;
    }
    if (slot.kind === "log") {
      this.paintLog(dom, slot);
      return;
    }
    if (slot.kind === "assistant") {
      this.paintAssistant(dom, slot);
      return;
    }
    if (slot.kind === "panel") {
      this.paintPanel(dom, slot);
      return;
    }
    if (slot.kind === "disk_map") {
      this.paintDiskMap(dom, slot);
      return;
    }
    if (slot.kind === "timeline") {
      this.paintTimeline(dom, slot);
      return;
    }
    if (slot.kind === "search") {
      this.paintSearchPanel(dom, slot);
      return;
    }
    if (slot.kind === "terminal") {
      this.paintTerminal(dom, slot);
      return;
    }
    if (slot.kind === "unsupported") {
      // The kind's name comes from the user's layout file: if the host
      // masked it, it is said — the same criterion as everywhere else.
      this.paintAux(dom, slot.kind_name, view, slot.kind_name_hostile);
      return;
    }
    if (slot.kind === "browser") {
      this.paintBrowser(dom, slot, cell);
      return;
    }
    // A `kind` this renderer does not know is painted as what it IS: a slot
    // that does not know how to paint. It used to fall back to the default
    // listing — TypeScript had already narrowed the type, so it compiled —
    // and a new host kind would have painted as a listing with `rows` set
    // to `undefined`, i.e. an empty table indistinguishable from an empty
    // directory.
    this.paintAux(dom, (slot as { kind: string }).kind, view);
  }

  /** In `render/places.ts`. */
  readonly paintTree = places.paintTree;

  /** In `render/places.ts`. */
  readonly paintPlaces = places.paintPlaces;

  /** In `render/viewer.ts`. */
  readonly paintMetadata = viewer.paintMetadata;

  /** In `render/viewer.ts`. */
  readonly paintMetadataBody = viewer.paintMetadataBody;

  /** In `render/viewer.ts`. */
  readonly paintPreview = viewer.paintPreview;

  /**
   * The process panel: the SAME tasks as the strip, with its cursor.
   *
   * There is no second list: two task lists drift apart, and the one you
   * see stops being the one that gets canceled.
   */
  paintProcesses(dom: SlotDom, slot: ProcessesSlotView, view: ViewSnapshot): void {
    // #400: the board's array is replaced when the tasks change, and the
    // cursor is a number; same pair, same panel — and no `scrollIntoView`.
    const cursor = String(slot.cursor);
    if (dom.painted?.slot === view.tasks && dom.painted.size === cursor) {
      return;
    }
    dom.painted = { slot: view.tasks, size: cursor };
    dom.root.setAttribute("aria-label", this.t("processes-title"));
    dom.title.textContent = this.t("processes-title");
    dom.scroller.className = "processes";
    if (view.tasks.length === 0) {
      dom.scroller.replaceChildren(note(this.t("processes-empty")));
      return;
    }
    const list = document.createElement("ul");
    list.className = "processes-rows";
    list.setAttribute("role", "listbox");
    for (const [i, t] of view.tasks.entries()) {
      const row = document.createElement("li");
      row.className = "processes-row";
      row.id = `process-row-${String(i)}`;
      row.setAttribute("role", "option");
      row.setAttribute("aria-selected", String(slot.cursor === i));
      row.append(taskNode(t, (k) => this.t(k)));
      list.append(row);
    }
    if (slot.cursor !== null) {
      list.setAttribute("aria-activedescendant", `process-row-${String(slot.cursor)}`);
      revealInView(
        list.querySelector(`#process-row-${String(slot.cursor)}`) ?? undefined,
      );
    }
    dom.scroller.replaceChildren(list);
  }

  /** In `render/log.ts`. */
  readonly paintLog = log.paintLog;
  readonly paintAssistant = assistant.paintAssistant;
  readonly paintTerminal = terminal.paintTerminal;

  /** In `render/panel.ts`. */
  readonly paintPanel = panelPlugin.paintPanel;

  /** In `render/diskmap.ts`. */
  readonly paintDiskMap = diskMap.paintDiskMap;
  /** In `render/timeline.ts`. */
  readonly paintTimeline = timeline.paintTimeline;
  /** In `render/searchpanel.ts`. */
  readonly paintSearchPanel = searchpanel.paintSearchPanel;

  /** In `render/log.ts`. */
  readonly sourceSelector = log.sourceSelector;

  /** In `render/log.ts`. */
  readonly createLogControls = log.createLogControls;

  /** In `render/log.ts`. */
  readonly scheduleLogRows = log.scheduleLogRows;

  paintAux(
    dom: SlotDom,
    kindName: string,
    view: ViewSnapshot,
    kindHostile = false,
  ): void {
    dom.root.setAttribute("aria-label", kindName);
    dom.title.textContent = "";
    if (kindHostile) {
      dom.title.replaceChildren(
        document.createTextNode(kindName),
        badge(this.t("hostile-name")),
      );
    }
    // #400: the status bar and the task strip were rebuilt on every paint,
    // and the rebuild restarted the progress bar's animation. The session
    // replaces each input when it changes, so the same objects are the same
    // bar.
    const remote = kindName === "status" ? remoteOf(view) : "";
    const inputs =
      kindName === "status"
        ? [view.status, view.status_items, view.connection.state, this.rejection, remote]
        : kindName === "tasks"
          ? [view.tasks]
          : null;
    if (inputs !== null) {
      const prev = dom.painted?.slot;
      if (
        Array.isArray(prev) &&
        prev.length === inputs.length &&
        prev.every((x, i) => x === inputs[i])
      ) {
        return;
      }
      dom.painted = { slot: inputs, size: "" };
    }
    if (kindName === "status") {
      dom.scroller.className = "statusbar";
      dom.scroller.setAttribute("role", "status");
      dom.scroller.setAttribute("aria-live", "polite");
      // The right-side elements (ADR 0132) come back by ID: the host
      // resolves the command against its current list and runs it through
      // the same dispatch as the key.
      const nodes = statusNodes(
        view.status,
        view.connection.state,
        (k) => this.t(k),
        this.rejection,
        view.status_items ?? [],
        (id) => {
          this.send({ action: "status_item_activate", id });
        },
      );
      // The toast survives a rebuild that does not change its text: the
      // cursor's size changes the bar on every move, and a new node replays
      // `toast-in` — the notice popped up again on each arrow. Detaching it
      // restarts the animation too, so its siblings move, not it.
      const toast = dom.scroller.querySelector(":scope > .status-message");
      const at = nodes.findIndex(
        (n) => n instanceof HTMLElement && n.classList.contains("status-message"),
      );
      if (toast !== null && at >= 0 && toast.textContent === nodes[at]?.textContent) {
        for (const c of [...dom.scroller.childNodes]) {
          if (c !== toast) {
            c.remove();
          }
        }
        toast.before(...nodes.slice(0, at));
        toast.after(...nodes.slice(at + 1));
      } else {
        dom.scroller.replaceChildren(...nodes);
      }
      if (remote !== "") {
        dom.scroller.prepend(remoteIndicator(remote));
      }
      return;
    }
    if (kindName === "tasks") {
      dom.scroller.className = "tasks";
      dom.scroller.setAttribute("role", "list");
      dom.scroller.replaceChildren(
        ...view.tasks.map((t) => taskNode(t, (k) => this.t(k))),
      );
      return;
    }
    dom.scroller.className = "empty";
    dom.scroller.textContent = kindName;
  }

  paintBrowser(
    dom: SlotDom,
    slot: BrowserSlotView,
    cell: { w: number; h: number },
  ): void {
    // The path in its own node, and not as the header's loose text: it is
    // the ONLY thing that can be truncated when it does not fit. With the
    // path as direct text, a long one pushed out of view everything that
    // came after it — the hostile △ and the skipped-entries notice — and
    // they disappeared silently, exactly the opposite of what they exist to
    // do. The title is only rebuilt if what it says changed. The "waiting"
    // notice is its last child and is handled apart (further below): it has
    // its own threshold and a node that is not recreated.
    const titleSignature = JSON.stringify([
      slot.path_display,
      slot.path_segments ?? null,
      slot.path_hostile,
      slot.generation,
      slot.filling_note ?? "",
      slot.results_note ?? "",
      slot.skipped_note,
      slot.names_note ?? "",
      slot.pruned_note ?? "",
      slot.hidden_note,
      slot.marked_note ?? "",
      slot.path_edit?.revision ?? null,
    ]);
    if (!unchanged(dom.title, titleSignature)) {
      this.paintBrowserTitle(dom, slot);
    }
    dom.root.setAttribute("aria-label", slot.path_display);
    dom.generation = slot.generation;
    if (
      !unchanged(dom.footer, JSON.stringify([slot.footer ?? "", slot.used_ratio ?? null]))
    ) {
      this.paintBrowserFooter(dom, slot);
    }
    // The thin line on the bottom border (ADR 0148): two pixels that say
    // something is arriving HERE, with no text and without taking a row
    // away from the listing.
    const incoming = slot.progress ?? null;
    if (incoming === null) {
      delete dom.root.dataset["progress"];
      dom.root.style.removeProperty("--slot-progress");
    } else {
      dom.root.dataset["progress"] = String(incoming);
      dom.root.style.setProperty("--slot-progress", `${String(incoming)}%`);
    }
    this.paintBrowserRest(dom, slot, cell);
  }

  /** The path line's `<input>`: its keys are its own, and the host decides
   *  where Enter leads and what Tab completes. Copying is the field's own
   *  Ctrl+C. */
  pathEditInput(slotId: number, edit: PathEditView): HTMLInputElement {
    const input = document.createElement("input");
    input.className = "path-edit";
    input.type = "text";
    input.spellcheck = false;
    input.autocomplete = "off";
    input.dataset["rev"] = String(edit.revision);
    input.value = edit.text;
    input.setAttribute("aria-label", this.t("help-cmd-pane-edit-path"));
    // The revision travels back: a late action from an `<input>` the host
    // already replaced is ignored instead of closing its successor.
    const line = { slot_id: slotId, revision: edit.revision };
    let gone = false;
    input.addEventListener("keydown", (e) => {
      // EVERY key is the line's, as in the terminal: none reaches the
      // keymap (Up would move the listing, F8 delete what is selected).
      e.stopPropagation();
      // Confirming an IME composition is not confirming the path.
      if (e.isComposing || (e.key !== "Enter" && e.key !== "Escape" && e.key !== "Tab")) {
        return;
      }
      e.preventDefault();
      if (e.key === "Enter") {
        this.send({ action: "path_edit_commit", ...line, text: input.value });
      } else if (e.key === "Escape") {
        gone = true;
        this.send({ action: "path_edit_cancel", ...line });
      } else {
        this.send({
          action: "path_edit_complete",
          ...line,
          text: input.value,
          cursor: input.selectionStart ?? input.value.length,
        });
      }
    });
    input.addEventListener("paste", (e) => {
      // Its first line only, as the terminal's: an `<input>` would join the
      // lines into one path nobody wrote.
      const pasted = e.clipboardData?.getData("text/plain");
      if (pasted === undefined) {
        return;
      }
      e.preventDefault();
      const first = firstLine(pasted);
      input.setRangeText(
        first,
        input.selectionStart ?? 0,
        input.selectionEnd ?? 0,
        "end",
      );
    });
    input.addEventListener("blur", () => {
      // A click elsewhere puts it away, as Escape does. Not the whole window
      // losing focus, and not the host's own repaint removing it.
      if (gone || !input.isConnected || !document.hasFocus()) {
        return;
      }
      gone = true;
      this.send({ action: "path_edit_cancel", ...line });
    });
    return input;
  }

  /** The path with its breadcrumbs and the listing's notices, in the slot's title. */
  paintBrowserTitle(dom: SlotDom, slot: BrowserSlotView): void {
    const edit = slot.path_edit ?? null;
    if (edit !== null) {
      // The path line (ADR 0190), in place of the breadcrumbs. Same
      // revision: the reader is typing in it, so it stays, caret and all.
      const old = dom.title.querySelector<HTMLInputElement>("input.path-edit");
      if (old?.dataset["rev"] !== String(edit.revision)) {
        const input = this.pathEditInput(slot.slot_id, edit);
        dom.title.replaceChildren(input);
        const place = (): void => {
          input.focus();
          if (edit.select_all) {
            input.select();
          } else {
            input.setSelectionRange(edit.cursor, edit.cursor);
          }
        };
        place();
        if (document.activeElement !== input) {
          // Only into an empty focus: a dialog's field that took it
          // meanwhile keeps it.
          requestAnimationFrame(() => {
            const now = document.activeElement;
            if (now === null || now === document.body) {
              place();
            }
          });
        }
      }
      return;
    }
    const path = document.createElement("span");
    path.className = "title-path";
    // Cut from the LEFT: the current folder is the segment that must show.
    const text = cutStart(path);
    const crumbs = slot.path_segments ?? [];
    if (crumbs.length === 0) {
      text.textContent = slot.path_display;
    } else {
      // BREADCRUMBS (bridge 65): one button per segment, with a separator;
      // the last one is the current directory and does not navigate. The
      // whole path stays in the node's `title` and in the slot's
      // `aria-label`, for whoever wants to read or copy it whole.
      path.title = slot.path_display;
      for (const [i, segment] of crumbs.entries()) {
        if (i > 0) {
          const sep = document.createElement("span");
          sep.className = "crumb-sep";
          sep.setAttribute("aria-hidden", "true");
          sep.textContent = "›";
          text.append(sep);
        }
        const crumb = document.createElement("button");
        crumb.type = "button";
        crumb.className = "crumb";
        // The LOCAL root reads as what it is, `/`: `(file)` named the
        // provider on every local listing, the common case, where it says
        // nothing (2026-10-08). Another scheme keeps its name — there it is
        // the information.
        crumb.textContent = i === 0 && /^[(⟨]file[)⟩]$/.test(segment) ? "/" : segment;
        const current = i === crumbs.length - 1;
        crumb.dataset["current"] = String(current);
        // The root (the scheme, `⟨file⟩`) is painted dimmed (phase D): it
        // says which provider the path belongs to, and it is the breadcrumb
        // that changes least.
        crumb.dataset["root"] = String(i === 0);
        crumb.disabled = current;
        if (!current) {
          crumb.addEventListener("click", () => {
            // With the listing generation that painted these breadcrumbs: if
            // the slot navigated meanwhile, the depth talked about a
            // different path and the host rejects it instead of
            // reinterpreting it.
            this.send({
              action: "breadcrumb_activate",
              slot_id: slot.slot_id,
              depth: i,
              generation: slot.generation,
            });
          });
        }
        text.append(crumb);
      }
    }
    dom.title.replaceChildren(path);
    if (slot.path_hostile) {
      // In FRONT of the path, outside it: inside, the left cut would hide it.
      dom.title.prepend(badge(this.t("hostile-name")));
    }
    // Everything that says the listing is NOT what it looks like, already
    // worded in Rust. Goes in the HEADER and not at the end of the list:
    // what is missing is not there, so there is no row where the reader
    // could stumble over it.
    //
    // The ORDER is the decision, and it is the same as the terminal's bar:
    // WARNINGS — the incomplete listing, the reinterpretation of names, the
    // marks that fell off — come before the marked COUNT. Room runs out,
    // and a truncated warning stops warning while a truncated count only
    // stops counting.
    //
    // `role="status"` only on the WARNINGS. The marked and the fill counts
    // are counters of something the reader just did or that is happening in
    // view: announcing them by voice on every keystroke turns the live
    // region into noise, and then the warning that does matter arrives
    // inside the noise.
    const notes: [string, string, boolean][] = [
      ["slot-filling", slot.filling_note ?? "", false],
      // A results tab's search, going or ended (bridge 119): a counter that
      // moves with every batch, so not a live region.
      ["slot-results", slot.results_note ?? "", false],
      ["slot-skipped", slot.skipped_note, true],
      ["slot-names", slot.names_note ?? "", true],
      ["slot-pruned", slot.pruned_note ?? "", true],
      ["slot-hidden", slot.hidden_note, true],
      ["slot-marked", slot.marked_note ?? "", false],
    ];
    for (const [cls, text, isWarning] of notes) {
      if (text === "") {
        continue;
      }
      const note = document.createElement("span");
      note.className = cls;
      if (isWarning) {
        note.setAttribute("role", "status");
      }
      note.textContent = text;
      dom.title.append(note);
    }
    dom.title.append(dom.busy);
  }

  /** The slot's footer: counts and the space indicator. */
  paintBrowserFooter(dom: SlotDom, slot: BrowserSlotView): void {
    // The footer (bridge 63): empty = off, and then it takes no row.
    const footer = slot.footer ?? "";
    dom.footer.textContent = footer;
    dom.footer.hidden = footer === "";
    // The space indicator (bridge 65): two pixels under the footer's text,
    // filled up to the volume's used space. No data, no bar.
    const used = slot.used_ratio ?? null;
    if (footer !== "" && used !== null) {
      const gauge = document.createElement("span");
      gauge.className = "slot-gauge";
      gauge.setAttribute("role", "progressbar");
      gauge.setAttribute("aria-valuemin", "0");
      gauge.setAttribute("aria-valuemax", "100");
      const pct = Math.round(Math.min(1, Math.max(0, used)) * 100);
      gauge.setAttribute("aria-valuenow", String(pct));
      gauge.dataset["level"] = pct >= 90 ? "critical" : pct >= 75 ? "high" : "normal";
      const fill = document.createElement("i");
      fill.style.width = `${String(pct)}%`;
      gauge.append(fill);
      dom.footer.append(gauge);
    }
  }

  /** The column header, the listing's state and the rows. */
  paintBrowserRest(
    dom: SlotDom,
    slot: BrowserSlotView,
    cell: { w: number; h: number },
  ): void {
    this.paintHeader(dom, slot);

    const total = slot.total_rows ?? slot.rows.length;
    dom.canvas.style.setProperty("height", `${total * cell.h}px`);
    // The mark ruler (ADR 0135): where the ones that are out of view are.
    const ruler = markRulerImage(slot.mark_ruler ?? [], MARK_RULER_SPANS);
    if (ruler === "") {
      dom.scroller.style.removeProperty("--mark-ruler");
      delete dom.scroller.dataset["ruler"];
    } else {
      dom.scroller.style.setProperty("--mark-ruler", ruler);
      dom.scroller.dataset["ruler"] = "true";
    }
    dom.scroller.setAttribute("role", "grid");
    dom.scroller.setAttribute("tabindex", "-1");
    dom.scroller.setAttribute("aria-rowcount", String(total));
    dom.scroller.setAttribute(
      "aria-busy",
      slot.state.state === "loading" ? "true" : "false",
    );
    // Waiting (#323). Until now there was only `aria-busy`, and NO rule that
    // painted it: against a slow SFTP the window gave no sign.
    //
    // The node is STABLE and hidden with an attribute, not created on every
    // paint. The threshold is an `animation-delay`, and an animation that
    // starts from zero every time its node is born never reaches 250ms:
    // `paint()` repaints every slot on EVERY update, so with a large listing
    // arriving in pages — or with the other pane working — the notice would
    // never have shown up, which is exactly the case it exists for.
    //
    // The VERB comes from the host, from the closed vocabulary it shares
    // with the terminal: "connecting…" and "loading…" are not the same, and
    // the case that uncovered #323 was the first.
    //
    // NO "Esc cancels". The window has no way to abort a listing in flight —
    // nothing clears `en_vuelo`/`drenando` from a key — and the repo has
    // that doctrine written three times in the `.ftl`s: never a fake
    // affordance. The day the abort exists, with its clean-cancellation
    // test, the sentence comes back.
    const loading = slot.state.state === "loading";
    dom.busy.hidden = !loading;
    if (slot.state.state === "loading") {
      const target = slot.state.target_display ?? "";
      const verb = this.t(slot.state.verb_key ?? "busy-listing");
      if (target === "") {
        // A refresh: it is not going anywhere, so no place is made up.
        dom.busy.replaceChildren(verb);
      } else {
        const going = document.createElement("span");
        going.className = "slot-busy-target";
        going.textContent = target;
        dom.busy.replaceChildren(verb, " ", going);
        if (slot.state.target_hostile === true) {
          // The path being navigated to paints different from what it is. It
          // is what the reader is looking at while they wait, so it is
          // marked.
          dom.busy.append(badge(this.t("hostile-name")));
        }
      }
    }

    if (slot.state.state === "error") {
      // With a RETRY, and not just the sentence. An error slot is what is
      // left when the listing could not be built, and the common case on
      // reopening is a remote connection asking for its password: with
      // nothing to click, the only way out was navigating somewhere else so
      // as to be able to come back.
      //
      // Retrying is the GESTURE that opens the question. The host does not
      // open it just by starting up on purpose — restoring a session is not
      // asking to connect — so this button is the missing half.
      const box = errorNode(this.t(slot.state.reason_key), slot.state.detail);
      const retry = document.createElement("button");
      retry.type = "button";
      retry.className = "slot-retry";
      retry.textContent = this.t("slot-retry");
      retry.addEventListener("click", () => {
        this.send({ action: "refresh_slot", slot_id: slot.slot_id });
      });
      box.append(retry);
      dom.canvas.replaceChildren(box);
      dom.rows.clear();
      return;
    }

    // A failure's notice is not a row, so the sweep below never removes it:
    // without this it stayed painted over the first row once the listing
    // came back.
    dom.canvas.querySelector(":scope > .error")?.remove();
    // The row stripes (bridge 80): turned on by the CONTAINER, not the row.
    // Every row always carries its parity, so a row recycled by scrolling
    // does not drag along the band from the spot it used to occupy.
    dom.canvas.dataset["stripes"] = String(this.lastView?.row_stripes ?? false);
    const wanted = new Set<number>();
    // The icon column is opened by the HOST for the whole listing (bridge
    // 62): with or without an icon, every row carries the cell. Deducing it
    // here from the visible rows would close it when scrolling to a page
    // with no icons, and it would shift every name.
    for (const [i, row] of slot.rows.entries()) {
      const index = slot.first_visible + i;
      wanted.add(row.key);
      const el = dom.rows.get(row.key) ?? newRow(dom, slot.slot_id, row.key);
      updateRow(el, row, index, cell.h, slot.icon_column);
    }
    for (const [key, el] of dom.rows) {
      if (!wanted.has(key)) {
        el.remove();
        dom.rows.delete(key);
      }
    }
    if (slot.cursor !== null) {
      const el = dom.rows.get(slot.cursor);
      if (el !== undefined) {
        dom.scroller.setAttribute("aria-activedescendant", el.id);
      }
    }
    if (total === 0) {
      dom.canvas.replaceChildren(emptyNode(this.t("listing-empty")));
      dom.rows.clear();
    }
    this.followCursor(dom, slot, cell.h);
  }

  /**
   * Scrolls the listing to a cursor that moved out of view. The host never
   * moves the window — only `set_visible_range` does — so without this a
   * key (an arrow, PgDn, an initial) left the cursor on an unpainted row.
   *
   * A batch that renumbered the listing (new generation, same directory)
   * moves the cursor's INDEX, not the reader: a view the wheel scrolled
   * away stays put. Another directory is always followed, and CENTRED: back
   * from a child the view sits at the top, and the minimal scroll pinned
   * the folder you came from to the bottom edge.
   */
  followCursor(dom: SlotDom, slot: BrowserSlotView, h: number): void {
    const before = dom.followed;
    if (before !== undefined && before.cursor === slot.cursor) {
      return;
    }
    const s = dom.scroller;
    const view = s.clientHeight;
    const inView = (c: number | null): boolean =>
      c !== null && c * h >= s.scrollTop && (c + 1) * h <= s.scrollTop + view;
    const own =
      before === undefined ||
      before.generation === slot.generation ||
      before.path !== slot.path_display ||
      inView(before.cursor);
    if (own && slot.cursor !== null) {
      if (view === 0) {
        // Not laid out yet: a `null` cursor asks again on the next paint.
        dom.followed = {
          cursor: null,
          generation: slot.generation,
          path: slot.path_display,
        };
        return;
      }
      const top = slot.cursor * h;
      const elsewhere = before !== undefined && before.path !== slot.path_display;
      if (elsewhere && !inView(slot.cursor)) {
        s.scrollTop = Math.max(0, top - Math.floor((view - h) / 2));
      } else if (top < s.scrollTop) {
        s.scrollTop = top;
      } else if (top + h > s.scrollTop + view) {
        s.scrollTop = top + h - view;
      }
      // The rows now in view come from the host; jsdom fires no `scroll`.
      this.scheduleRange(slot.slot_id, dom);
    }
    dom.followed = {
      cursor: slot.cursor,
      generation: slot.generation,
      path: slot.path_display,
    };
  }

  /** In `render/menus.ts`. */
  readonly paintHeader = menus.paintHeader;

  /** In `render/ai.ts`. */
  readonly paintAiRename = ai.paintAiRename;

  /** In `render/organize.ts`. */
  readonly paintOrganize = organize.paintOrganize;

  /** In `render/dialogs.ts`. */
  readonly dialogField = dialogs.dialogField;

  /** In `render/dialogs.ts`. */
  readonly paintDialogs = dialogs.paintDialogs;
}
