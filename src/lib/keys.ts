/**
 * Layout-independent hotkey matching. `KeyboardEvent.key` is the typed character, so on a
 * Russian (or any non-Latin) layout Ctrl+K arrives as "л". `KeyboardEvent.code` names the
 * physical key ("KeyK") and stays the same for every layout.
 */
type AnyKeyEvent = Pick<KeyboardEvent, "key" | "code">;

/** True when the event is the letter key `letter` (a–z) in any keyboard layout. */
export function isLetter(e: AnyKeyEvent, letter: string): boolean {
  const l = letter.toLowerCase();
  return e.code === `Key${l.toUpperCase()}` || e.key.toLowerCase() === l;
}

/** Digit 0–9 from the top row or the numpad, in any layout; null if the key is not a digit. */
export function digitOf(e: AnyKeyEvent): number | null {
  const m = /^(?:Digit|Numpad)(\d)$/.exec(e.code);
  if (m) return Number(m[1]);
  return /^\d$/.test(e.key) ? Number(e.key) : null;
}

/** The "/" key: the physical slash key or a typed "/" (e.g. Shift+\ on a Russian layout). */
export function isSlash(e: AnyKeyEvent): boolean {
  return e.key === "/" || e.code === "Slash" || e.code === "NumpadDivide";
}
