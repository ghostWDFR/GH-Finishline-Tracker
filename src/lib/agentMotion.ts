import { flushSync } from "react-dom";

/**
 * Shows the changes that arrive from outside the window (an agent, another editor) as motion,
 * so you can watch what the agent does: a card flies from its old place to the new one, its
 * neighbours make room, a new card grows in, a removed one fades away, and every record that was
 * changed is outlined for a moment.
 *
 * How a view takes part:
 * - `data-flip="<record id>"` on an element that can move (a board card, a calendar entry);
 * - `data-flip-scope` on the box that clips it (a column, a day): a move from one such box to
 *   another is drawn above the page, because the box would cut the card off on its way out;
 * - `data-rec="<record id>"` on an element that only shows the record (a table row): it gets the
 *   outline and nothing else.
 *
 * The positions are measured before and after the new data is drawn, in the same frame
 * (`flushSync`), so the page is never painted in between.
 */

const EASE = "cubic-bezier(0.3, 0.7, 0.2, 1)";
const SLIDE_MS = 420;
const STAGGER_MS = 70;
/** With more moving cards than this (a sync, an import) the change is shown without flights. */
const MAX_FLIGHTS = 24;

interface Seen {
  el: HTMLElement;
  rect: DOMRect;
  scope: Element | null;
  clip: DOMRect | null;
}

/** A card in the air: the copy that is seen flying, the hidden card it stands for, and its place. */
interface Flight {
  ghost: HTMLElement;
  el: HTMLElement;
  to: DOMRect;
}

/** Cards in the air. What happens to them when the next change arrives is in `keepFlights`. */
const flying = new Map<string, Flight>();

let paused = false;
/** Called by a view while the user drags a card: outside changes are then drawn without motion. */
export function pauseAgentMotion(on: boolean) {
  paused = on;
}

const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const accent = () => getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "currentColor";

function capture(): Map<string, Seen> {
  const seen = new Map<string, Seen>();
  document.querySelectorAll<HTMLElement>("[data-flip]").forEach((el) => {
    const id = el.dataset.flip!;
    if (seen.has(id)) return;
    const air = flying.get(id);
    if (air) {
      seen.set(id, { el, rect: air.ghost.getBoundingClientRect(), scope: null, clip: null });
      return;
    }
    const rect = el.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const scope = el.closest("[data-flip-scope]");
    seen.set(id, { el, rect, scope, clip: scope?.getBoundingClientRect() ?? null });
  });
  return seen;
}

/**
 * Draw the new data (`commit`) and animate the difference. `touched` holds the ids of the
 * records that were added or changed.
 */
export function showExternalChange(commit: () => void, touched: Set<string>) {
  if (paused || document.hidden) return commit();
  const still = reducedMotion();
  const first = still ? new Map<string, Seen>() : capture();
  flushSync(commit);
  const later = new Set<string>(); // outlined when their own animation ends
  if (!still) {
    const kept = keepFlights();
    const last = capture();
    // A flight that goes on is not a new move, and its card is outlined when it lands.
    for (const id of kept) {
      first.delete(id);
      last.delete(id);
      later.add(id);
    }
    play(first, last, later);
  }
  document.querySelectorAll<HTMLElement>("[data-rec], [data-flip]").forEach((el) => {
    const id = el.dataset.rec ?? el.dataset.flip!;
    if (touched.has(id) && !later.has(id)) outline(el);
  });
}

function play(first: Map<string, Seen>, last: Map<string, Seen>, later: Set<string>) {
  const moves: { id: string; from: Seen; to: Seen }[] = [];
  const entered: Seen[] = [];
  for (const [id, to] of last) {
    const from = first.get(id);
    if (!from) entered.push(to), later.add(id);
    else if (Math.abs(from.rect.left - to.rect.left) >= 1 || Math.abs(from.rect.top - to.rect.top) >= 1) moves.push({ id, from, to });
  }
  const gone = [...first].filter(([id]) => !last.has(id)).map(([, from]) => from);
  if (moves.length + entered.length + gone.length > MAX_FLIGHTS) return later.clear();

  let n = 0;
  for (const { id, from, to } of moves) {
    if (from.scope !== to.scope) {
      later.add(id);
      fly(id, from, to, n++ * STAGGER_MS);
    } else {
      to.el.animate([{ transform: `translate(${from.rect.left - to.rect.left}px, ${from.rect.top - to.rect.top}px)` }, { transform: "none" }], { duration: SLIDE_MS, easing: EASE });
    }
  }
  for (const to of entered) {
    const a = to.el.animate(
      [
        { opacity: 0, transform: "scale(0.86) translateY(-8px)" },
        { opacity: 1, transform: "none" },
      ],
      { duration: 340, easing: EASE, delay: n++ * STAGGER_MS, fill: "backwards" },
    );
    a.onfinish = () => outline(to.el);
  }
  for (const from of gone) leave(from);
}

/** Where a card is seen from: a card scrolled out of its box starts or ends at the box's edge, faded. */
function visible(s: Seen): { left: number; top: number; hidden: boolean } {
  const { rect, clip } = s;
  if (!clip || (rect.bottom > clip.top + 4 && rect.top < clip.bottom - 4)) return { left: rect.left, top: rect.top, hidden: false };
  return { left: rect.left, top: rect.top < clip.top ? clip.top : clip.bottom - rect.height, hidden: true };
}

/**
 * Layer of a card in the air: one an agent moved (the ghost here) and one held or landing on the
 * board (`DragOverlay` in Tasks). Above the page and the title bar (z-50), below the backdrop (z-60)
 * and the side panel (z-70) of an open task, so the card passes under the panel, never over it.
 */
export const CARD_IN_AIR_Z = 55;

function ghostOf(el: HTMLElement, rect: DOMRect): HTMLElement {
  const ghost = el.cloneNode(true) as HTMLElement;
  for (const node of [ghost, ...ghost.querySelectorAll<HTMLElement>("[data-flip], [data-rec], [data-tip]")]) {
    node.removeAttribute("data-flip");
    node.removeAttribute("data-rec");
    node.removeAttribute("data-tip");
  }
  Object.assign(ghost.style, {
    position: "fixed",
    left: `${rect.left}px`,
    top: `${rect.top}px`,
    width: `${rect.width}px`,
    height: `${rect.height}px`,
    margin: "0",
    zIndex: String(CARD_IN_AIR_Z),
    pointerEvents: "none",
    visibility: "visible",
    willChange: "transform",
  });
  ghost.setAttribute("aria-hidden", "true");
  document.body.appendChild(ghost);
  return ghost;
}

function land(air: Flight) {
  air.ghost.remove();
  air.el.style.visibility = "";
}

/**
 * Called when a change arrives while cards are in the air. Changes often come in a row (an agent
 * makes several, one after another), and most of them are not about the flying card.
 *
 * A card whose place is still where it was heading flies on, untouched. Ending its flight and
 * starting a new one from the point it had reached made the card stop in the air for a moment,
 * over whatever column it was crossing, at every change that arrived on the way.
 *
 * A card whose place did change (it was moved again, or its neighbours shifted) is put down, and
 * `play` sends it on from where it is. Returns the ids of the flights that go on.
 */
function keepFlights(): Set<string> {
  const kept = new Set<string>();
  for (const [id, air] of flying) {
    const el = document.querySelector<HTMLElement>(`[data-flip="${CSS.escape(id)}"]`);
    const rect = el?.getBoundingClientRect();
    if (!el || !rect || Math.abs(rect.left - air.to.left) >= 1 || Math.abs(rect.top - air.to.top) >= 1) {
      land(air);
      flying.delete(id);
      continue;
    }
    // The card may have been drawn anew: the flight then stands for the new element.
    if (el !== air.el) {
      air.el.style.visibility = "";
      el.style.visibility = "hidden";
      air.el = el;
    }
    kept.add(id);
  }
  return kept;
}

/** The card is lifted, carried across the page in a shallow arc and put down in its new place. */
function fly(id: string, from: Seen, to: Seen, delay: number) {
  const a = visible(from);
  const b = visible(to);
  const sx = a.left - to.rect.left;
  const sy = a.top - to.rect.top;
  const ex = b.left - to.rect.left;
  const ey = b.top - to.rect.top;
  const distance = Math.hypot(ex - sx, ey - sy);
  const lean = Math.sign(ex - sx) * 2.5;
  const color = accent();
  const glow = (pct: number, y: number, blur: number) => `drop-shadow(0 ${y}px ${blur}px color-mix(in oklab, ${color} ${pct}%, transparent))`;

  const ghost = ghostOf(to.el, to.rect);
  to.el.style.visibility = "hidden";
  const air: Flight = { ghost, el: to.el, to: to.rect };
  flying.set(id, air);

  const anim = ghost.animate(
    [
      { transform: `translate(${sx}px, ${sy}px) scale(1) rotate(0deg)`, opacity: a.hidden ? 0 : 1, filter: glow(0, 0, 0), outline: "2px solid transparent", outlineOffset: "0px" },
      {
        transform: `translate(${(sx + ex) / 2}px, ${(sy + ey) / 2 - 16}px) scale(1.06) rotate(${lean}deg)`,
        opacity: 1,
        filter: glow(45, 14, 18),
        outline: `2px solid ${color}`,
        outlineOffset: "0px",
      },
      { transform: `translate(${ex}px, ${ey}px) scale(1) rotate(0deg)`, opacity: b.hidden ? 0 : 1, filter: glow(0, 0, 0), outline: `2px solid ${color}`, outlineOffset: "0px" },
    ],
    { duration: Math.min(760, 420 + distance * 0.35), easing: "cubic-bezier(0.45, 0, 0.2, 1)", delay, fill: "both" },
  );
  anim.onfinish = () => {
    if (flying.get(id) !== air) return;
    flying.delete(id);
    land(air);
    if (!b.hidden) outline(to.el);
  };
}

/** A card that left the view (archived, deleted, moved out of the filter) shrinks and fades where it was. */
function leave(from: Seen) {
  const at = visible(from);
  if (at.hidden) return;
  const ghost = ghostOf(from.el, from.rect);
  ghost.animate(
    [
      { opacity: 1, transform: "scale(1)" },
      { opacity: 0, transform: "scale(0.88)" },
    ],
    { duration: 300, easing: EASE, fill: "forwards" },
  ).onfinish = () => ghost.remove();
}

/** "This was just changed": an accent outline that holds for a moment and fades. */
function outline(el: HTMLElement) {
  if (!el.isConnected) return;
  const color = accent();
  if (el.tagName === "TR") {
    // A table row has no outline of its own; tint it instead.
    el.animate([{ backgroundColor: `color-mix(in oklab, ${color} 22%, transparent)` }, { backgroundColor: `color-mix(in oklab, ${color} 22%, transparent)`, offset: 0.3 }, { backgroundColor: "transparent" }], { duration: 1600, easing: "ease-out" });
    return;
  }
  el.animate(
    [
      { outline: `2px solid ${color}`, outlineOffset: "0px" },
      { outline: `2px solid ${color}`, outlineOffset: "0px", offset: 0.3 },
      { outline: "2px solid transparent", outlineOffset: "0px" },
    ],
    { duration: 1600, easing: "ease-out" },
  );
}
