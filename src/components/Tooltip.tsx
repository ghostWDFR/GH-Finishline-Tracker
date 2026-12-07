import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

/**
 * Tooltips drawn by the program in the colours of the current theme.
 *
 * An element asks for one with `data-tip="text"`. Do not use the `title` attribute: the system
 * draws that one in its own style, which does not follow the theme.
 *
 * Mounted once (see App). It listens on the whole window, so no element needs its own handlers.
 */

const SHOW_AFTER_MS = 450;
/** Moving from one element to the next within this time shows the next tooltip at once. */
const KEEP_WARM_MS = 300;
const GAP = 8;
const EDGE = 8;
/** A taller element gets its tooltip next to the pointer, not above its far-away top edge. */
const TALL = 56;

interface Tip {
  text: string;
  rect: DOMRect;
  pointerY: number;
}

export function Tooltips() {
  const [tip, setTip] = useState<Tip | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let anchor: Element | null = null;
    let shown = false;
    let hiddenAt = 0;
    let timer: number | undefined;
    let watch: number | undefined;

    const hide = () => {
      window.clearTimeout(timer);
      window.clearInterval(watch);
      if (!shown) return;
      shown = false;
      hiddenAt = performance.now();
      setTip(null);
    };
    const show = (el: Element, pointerY: number) => {
      const text = el.getAttribute("data-tip");
      if (!text || !el.isConnected) return;
      shown = true;
      setTip({ text, rect: el.getBoundingClientRect(), pointerY });
      // The element can disappear or change its text without the pointer moving.
      window.clearInterval(watch);
      watch = window.setInterval(() => {
        if (!el.isConnected || el.getAttribute("data-tip") !== text) hide();
      }, 250);
    };
    const over = (e: PointerEvent) => {
      if (e.pointerType === "touch") return;
      const el = (e.target as Element | null)?.closest?.("[data-tip]") ?? null;
      if (el === anchor) return;
      anchor = el;
      window.clearTimeout(timer);
      // No tooltip while a button is held: the pointer is dragging something.
      if (!el || !el.getAttribute("data-tip") || e.buttons) return hide();
      const y = e.clientY;
      if (shown || performance.now() - hiddenAt < KEEP_WARM_MS) show(el, y);
      else timer = window.setTimeout(() => show(el, y), SHOW_AFTER_MS);
    };
    // After a click or a key the tooltip stays away until the pointer enters an element again.
    const dismiss = () => hide();
    const left = () => {
      anchor = null;
      hide();
    };

    window.addEventListener("pointerover", over, true);
    window.addEventListener("pointerdown", dismiss, true);
    window.addEventListener("keydown", dismiss, true);
    window.addEventListener("wheel", dismiss, { capture: true, passive: true });
    window.addEventListener("scroll", dismiss, true);
    window.addEventListener("blur", left);
    document.documentElement.addEventListener("pointerleave", left);
    return () => {
      hide();
      window.removeEventListener("pointerover", over, true);
      window.removeEventListener("pointerdown", dismiss, true);
      window.removeEventListener("keydown", dismiss, true);
      window.removeEventListener("wheel", dismiss, true);
      window.removeEventListener("scroll", dismiss, true);
      window.removeEventListener("blur", left);
      document.documentElement.removeEventListener("pointerleave", left);
    };
  }, []);

  // Place it above the element, centred; below when there is no room above; always inside the window.
  useLayoutEffect(() => {
    if (!tip || !box.current) return setPos(null);
    const { width, height } = box.current.getBoundingClientRect();
    const { rect, pointerY } = tip;
    const tall = rect.height > TALL;
    const above = (tall ? pointerY - 6 : rect.top) - GAP - height;
    const below = tall ? pointerY + 20 : rect.bottom + GAP;
    const top = above >= EDGE ? above : Math.min(below, window.innerHeight - height - EDGE);
    const left = Math.max(EDGE, Math.min(rect.left + rect.width / 2 - width / 2, window.innerWidth - width - EDGE));
    setPos({ left, top });
  }, [tip]);

  if (!tip) return null;
  return createPortal(
    <div
      ref={box}
      role="tooltip"
      className={
        "tooltip pointer-events-none fixed z-[300] max-w-[320px] rounded-lg border border-line bg-raised px-2.5 py-1.5 " +
        "text-xs leading-snug whitespace-pre-line break-words text-text shadow-[var(--shadow)]"
      }
      style={pos ? { left: pos.left, top: pos.top } : { left: 0, top: 0, visibility: "hidden" }}
    >
      {tip.text}
    </div>,
    document.body,
  );
}
