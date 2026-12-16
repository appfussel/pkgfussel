export const FLAVORS = [
  { id: "latte", name: "Latte" },
  { id: "frappe", name: "Frappé" },
  { id: "macchiato", name: "Macchiato" },
  { id: "mocha", name: "Mocha" },
] as const;

export type Flavor = (typeof FLAVORS)[number]["id"];
/** `system` picks Latte or Mocha from the desktop's light/dark setting. */
export type Theme = Flavor | "system";

const KEY = "theme";
const dark = window.matchMedia("(prefers-color-scheme: dark)");

export function storedTheme(): Theme {
  const value = localStorage.getItem(KEY);
  return value === "system" || FLAVORS.some((f) => f.id === value) ? (value as Theme) : "system";
}

function resolve(theme: Theme): Flavor {
  if (theme !== "system") return theme;
  return dark.matches ? "mocha" : "latte";
}

/** Applies the stored theme and follows the desktop setting while `system` is chosen. */
export function initTheme() {
  const apply = () => (document.documentElement.dataset.theme = resolve(storedTheme()));
  apply();
  dark.addEventListener("change", apply);
}

/** Stores `theme` and applies it. */
export function setTheme(theme: Theme) {
  localStorage.setItem(KEY, theme);
  document.documentElement.dataset.theme = resolve(theme);
}
