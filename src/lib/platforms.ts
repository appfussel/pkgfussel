/** Kotlin Multiplatform platforms, as packages name them after their source sets. */

import type { Platform } from "./api";

const ORDER = ["common", "android", "jvm", "desktop", "native", "apple", "ios", "macos", "tvos", "watchos", "linux", "mingw", "js", "wasm"];
const LABELS: Record<string, string> = {
  common: "Shared",
  android: "Android",
  ios: "iOS",
  jvm: "JVM",
  js: "JS",
  wasm: "Wasm",
  macos: "macOS",
  tvos: "tvOS",
  watchos: "watchOS",
  mingw: "Windows",
};
const COLORS: Record<string, string> = { common: "blue", android: "green", ios: "mauve", jvm: "peach", desktop: "teal", apple: "pink", native: "sapphire" };

/** The platforms the packages are declared for, `common` first. */
export const platformsOf = (packages: { platforms: string[] }[]) =>
  [...new Set(packages.flatMap((p) => p.platforms))].sort(
    (a, b) => (ORDER.indexOf(a) + 1 || 99) - (ORDER.indexOf(b) + 1 || 99) || a.localeCompare(b),
  );

export const platformLabel = (p: string) => LABELS[p] ?? p.charAt(0).toUpperCase() + p.slice(1);

export const platformColor = (p: string) => `var(--ctp-${COLORS[p] ?? "lavender"})`;

/** The platforms whose dependencies `name` gets too; without a hierarchy, `common` is above all. */
export function ancestors(hierarchy: Platform[], name: string): Set<string> {
  const out = new Set<string>();
  if (!hierarchy.length) {
    if (name !== "common") out.add("common");
    return out;
  }
  const todo = [name];
  for (let next = todo.pop(); next !== undefined; next = todo.pop()) {
    for (const parent of hierarchy.find((p) => p.name === next)?.parents ?? []) {
      if (out.has(parent)) continue;
      out.add(parent);
      todo.push(parent);
    }
  }
  return out;
}

/** Of `platforms`, the one that covers `name` already, if any. */
export const coveredBy = (hierarchy: Platform[], platforms: string[], name: string) => {
  const above = ancestors(hierarchy, name);
  return platforms.find((p) => p !== name && above.has(p)) ?? null;
};
