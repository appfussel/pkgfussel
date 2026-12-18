import { onMount } from "svelte";
import { useProject } from "./project.svelte";
import { stored } from "uifussel/lib/stored.svelte";

/** A key combination like `Ctrl+Shift+F`: modifiers in the order Ctrl, Alt, Shift, then the key. */
export type Combo = string;

export const SHORTCUTS = [
  { id: "refresh", label: "Refresh", group: "Project", combo: "F5" },
  { id: "filter", label: "Filter the list", group: "Project", combo: "Ctrl+F" },
  { id: "addPackage", label: "Add package…", group: "Project", combo: "Ctrl+N" },
  { id: "packages", label: "Show packages", group: "Views", combo: "Alt+1" },
  { id: "sizes", label: "Show sizes", group: "Views", combo: "Alt+2" },
  { id: "audit", label: "Show audit", group: "Views", combo: "Alt+3" },
  { id: "projectSettings", label: "Project settings", group: "Views", combo: "Ctrl+Shift+S" },
  { id: "console", label: "Show or hide the console", group: "Views", combo: "Ctrl+J" },
  { id: "openProject", label: "Open project…", group: "Window", combo: "Ctrl+O" },
  { id: "newTab", label: "New tab", group: "Window", combo: "Ctrl+T" },
  { id: "closeTab", label: "Close tab", group: "Window", combo: "Ctrl+W" },
  { id: "nextTab", label: "Next tab", group: "Window", combo: "Ctrl+Tab" },
  { id: "previousTab", label: "Previous tab", group: "Window", combo: "Ctrl+Shift+Tab" },
  { id: "settings", label: "Settings", group: "Window", combo: "Ctrl+," },
  { id: "palette", label: "Find action…", group: "Window", combo: "Ctrl+Shift+A" },
] as const;

export type ShortcutId = (typeof SHORTCUTS)[number]["id"];

/** Keys that do not need a modifier to make a shortcut. */
const BARE = /^F\d{1,2}$/;
const MODIFIERS = new Set(["Control", "Alt", "Shift", "Meta", "AltGraph", "CapsLock"]);

/** The combination a key press makes; `null` for a press of a modifier alone. */
export function comboOf(e: KeyboardEvent): Combo | null {
  if (MODIFIERS.has(e.key)) return null;
  // Letters and digits by their position, so Shift and the keyboard layout do not change them.
  let key = e.code.startsWith("Key") ? e.code.slice(3) : e.code.startsWith("Digit") ? e.code.slice(5) : e.key;
  if (key === " ") key = "Space";
  else if (key.length === 1) key = key.toUpperCase();
  const parts = [e.ctrlKey ? "Ctrl" : "", e.altKey ? "Alt" : "", e.shiftKey ? "Shift" : "", key];
  return parts.filter(Boolean).join("+");
}

/** Whether `combo` may be used as a shortcut: with Ctrl or Alt, or a function key. */
export function usable(combo: Combo): boolean {
  const parts = combo.split("+");
  return parts.includes("Ctrl") || parts.includes("Alt") || BARE.test(parts[parts.length - 1]);
}

/** `Ctrl+Shift+F` as the parts to draw as keys. */
export function keysOf(combo: Combo): string[] {
  return combo.split(/\+(?!$)/);
}

class Shortcuts {
  /** Changed shortcuts by id; `""` turns one off. */
  #overrides = stored<Partial<Record<ShortcutId, Combo>>>("shortcuts", {});
  /** Set while Settings waits for a new combination, so pressing it does not run anything. */
  recording = $state(false);

  get(id: ShortcutId): Combo {
    return this.#overrides.value[id] ?? SHORTCUTS.find((s) => s.id === id)!.combo;
  }

  changed(id: ShortcutId): boolean {
    return id in this.#overrides.value && this.#overrides.value[id] !== SHORTCUTS.find((s) => s.id === id)!.combo;
  }

  set(id: ShortcutId, combo: Combo) {
    this.#overrides.value = { ...this.#overrides.value, [id]: combo };
  }

  reset(id: ShortcutId) {
    const { [id]: _, ...rest } = this.#overrides.value;
    this.#overrides.value = rest;
  }

  resetAll() {
    this.#overrides.value = {};
  }

  /** The shortcuts other than `id` that use `combo`. */
  clashes(id: ShortcutId, combo: Combo): ShortcutId[] {
    return combo ? SHORTCUTS.filter((s) => s.id !== id && this.get(s.id) === combo).map((s) => s.id) : [];
  }

  /** The shortcut a key press triggers. */
  match(e: KeyboardEvent): ShortcutId | null {
    const combo = comboOf(e);
    if (!combo) return null;
    return SHORTCUTS.find((s) => this.get(s.id) === combo)?.id ?? null;
  }

  /** `label (Ctrl+Shift+F)` for a tooltip; just the label when the shortcut is off. */
  title(label: string, id: ShortcutId): string {
    const combo = this.get(id);
    return combo ? `${label} (${combo})` : label;
  }
}

export const shortcuts = new Shortcuts();

/** Runs `run` when the shortcut `id` is pressed while this component's project is the shown one. */
export function useShortcut(id: ShortcutId, run: () => void) {
  const project = useProject();
  onMount(() => {
    project.commands.set(id, run);
    return () => {
      if (project.commands.get(id) === run) project.commands.delete(id);
    };
  });
}
