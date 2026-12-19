/** Theme presets. The colours of each preset live in `styles.css` under `[data-theme="<id>"]`. */

export type ThemeMode = "dark" | "light";

/** `mode` selects the base (status colours, shadows, scrim) that the preset builds on. */
export const THEMES = [
  { id: "dark", label: "Dark", mode: "dark" },
  { id: "light", label: "Light", mode: "light" },
  { id: "midnight", label: "Midnight", mode: "dark" },
  { id: "arctic", label: "Arctic", mode: "dark" },
  { id: "forest", label: "Forest", mode: "dark" },
  { id: "mocha", label: "Mocha", mode: "dark" },
  { id: "plum", label: "Plum", mode: "dark" },
  { id: "terminal", label: "Terminal", mode: "dark" },
  { id: "contrast", label: "High contrast", mode: "dark" },
  { id: "sky", label: "Sky", mode: "light" },
  { id: "mint", label: "Mint", mode: "light" },
  { id: "sepia", label: "Sepia", mode: "light" },
  { id: "blossom", label: "Blossom", mode: "light" },
] as const satisfies readonly { id: string; label: string; mode: ThemeMode }[];

export type Theme = (typeof THEMES)[number];

/** Reads a stored theme id. An unknown value falls back to the default dark theme. */
export function findTheme(id?: string | null): Theme {
  return THEMES.find((t) => t.id === id) ?? THEMES[0];
}

/** The preset after this one in the list, wrapping around. */
export function nextTheme(id?: string | null): Theme {
  const i = THEMES.findIndex((t) => t.id === findTheme(id).id);
  return THEMES[(i + 1) % THEMES.length];
}

/** Attributes that make an element (the page or a preview swatch) use a preset's colours. */
export function themeAttrs(theme: Theme): { "data-theme": string; "data-mode": ThemeMode } {
  return { "data-theme": theme.id, "data-mode": theme.mode };
}

let unfreeze = 0;

/**
 * Switches the page to a preset. Colour transitions are held off for the switch: otherwise every
 * element with `transition-colors` animates to the new colours at once and the whole window is
 * repainted frame by frame, which stalls weaker machines.
 */
export function applyTheme(id?: string | null): void {
  const theme = findTheme(id);
  const root = document.documentElement;
  if (root.dataset.theme === theme.id && root.dataset.mode === theme.mode) return;
  root.classList.add("theme-switch");
  root.dataset.theme = theme.id;
  root.dataset.mode = theme.mode;
  // Apply the new colours while transitions are off, then let them work again.
  void getComputedStyle(root).color;
  cancelAnimationFrame(unfreeze);
  unfreeze = requestAnimationFrame(() => (unfreeze = requestAnimationFrame(() => root.classList.remove("theme-switch"))));
}
