<script lang="ts">
  import { tick, untrack } from "svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import { baseName } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { FolderIcon, SearchIcon } from "../lib/icons";
  import { palette, type PaletteItem } from "../lib/palette.svelte";
  import { keysOf, shortcuts, SHORTCUTS, type ShortcutId } from "../lib/shortcuts.svelte";
  import { stored } from "uifussel/lib/stored.svelte";
  import { tabs } from "../lib/tabs.svelte";

  /** Every action of the window and the shown project, found by typing. */
  let { command }: { command: (id: ShortcutId) => (() => void) | undefined } = $props();

  const RECENT = 8;
  const recent = stored<string[]>("palette.recent", []);
  let items = $state.raw<PaletteItem[]>([]);
  let query = $state("");
  let active = $state(0);
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLUListElement>();

  const key = (i: PaletteItem) => `${i.group}\u0000${i.label}`;

  async function gather() {
    const state = tabs.page ? null : tabs.active.state;
    const commands: PaletteItem[] = SHORTCUTS.filter((s) => s.id !== "palette").flatMap((s) => {
      const run = command(s.id);
      return run ? [{ label: s.label, group: s.group, keys: shortcuts.get(s.id) || undefined, run }] : [];
    });
    const open = new Set(tabs.list.map((t) => t.state?.root));
    const recent: PaletteItem[] = (app.settings.recentProjects ?? [])
      .filter((p) => !open.has(p))
      .map((p) => ({ label: `Open ${baseName(p)}`, group: "Recent", icon: FolderIcon, run: () => tabs.open(p, "new") }));
    const added = (state ? await Promise.all([...state.paletteSources].map((s) => Promise.resolve(s()).catch(() => []))) : []).flat();
    // A view's entry for what a shortcut does too stands for both, with the shortcut's keys.
    const same = (a: PaletteItem, b: PaletteItem) => a.label.toLowerCase() === b.label.toLowerCase();
    for (const item of added) item.keys ??= commands.find((c) => same(c, item))?.keys;
    items = [...commands.filter((c) => !added.some((a) => same(a, c))), ...added, ...recent];
  }

  $effect(() => {
    if (!palette.open) return;
    untrack(() => {
      query = "";
      active = 0;
      items = [];
      gather();
    });
    tick().then(() => input?.focus());
  });

  /** Every word of the query in the label or group, best when the label starts with the query. */
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const order = recent.value;
    if (!q) {
      const rank = (i: PaletteItem) => {
        const at = order.indexOf(key(i));
        return at < 0 ? RECENT : at;
      };
      return [...items].sort((a, b) => rank(a) - rank(b));
    }
    const words = q.split(/\s+/);
    const scored = items.flatMap((i) => {
      const label = i.label.toLowerCase();
      const text = `${label} ${i.group.toLowerCase()}`;
      if (!words.every((w) => text.includes(w))) return [];
      const score = label.startsWith(q) ? 0 : label.split(/[\s/]+/).some((w) => w.startsWith(words[0])) ? 1 : 2;
      return [{ i, score: score - (order.includes(key(i)) ? 0.5 : 0) }];
    });
    return scored.sort((a, b) => a.score - b.score).map((s) => s.i);
  });

  $effect(() => {
    void query;
    active = 0;
  });

  const close = () => (palette.open = false);

  const choose = (item: PaletteItem | undefined) => {
    if (!item || item.disabled) return;
    close();
    recent.value = [key(item), ...recent.value.filter((k) => k !== key(item))].slice(0, RECENT);
    item.run();
  };

  const move = (step: number) => {
    if (!shown.length) return;
    active = (active + step + shown.length) % shown.length;
    tick().then(() => list?.children[active]?.scrollIntoView({ block: "nearest" }));
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown") move(1);
    else if (e.key === "ArrowUp") move(-1);
    else if (e.key === "Enter") choose(shown[active]);
    else if (e.key === "Escape") close();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
</script>

{#if palette.open}
  <div class="backdrop palette-backdrop" onmousedown={(e) => e.target === e.currentTarget && close()} role="presentation">
    <div class="palette" role="dialog" aria-label="Find action">
      <label class="search palette-search">
        <Icon of={SearchIcon} />
        <input bind:this={input} bind:value={query} placeholder="Type an action, a workspace or a project" onkeydown={onKeyDown} />
      </label>
      {#if shown.length}
        <ul class="palette-list" bind:this={list} role="listbox">
          {#each shown as item, n (key(item))}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <li
              class="palette-item{n === active ? ' active' : ''}{item.disabled ? ' disabled' : ''}"
              role="option"
              aria-selected={n === active}
              aria-disabled={!!item.disabled}
              title={item.disabled || undefined}
              onmousemove={() => (active = n)}
              onclick={() => choose(item)}
            >
              <span class="palette-icon">{#if item.icon}<Icon of={item.icon} size={14} />{/if}</span>
              <span class="ellipsis palette-label">{item.label}</span>
              {#if item.disabled}<span class="ellipsis palette-reason">{item.disabled}</span>{/if}
              <span class="palette-group">{item.group}</span>
              {#if item.keys}<span class="palette-keys">{#each keysOf(item.keys) as k (k)}<kbd>{k}</kbd>{/each}</span>{/if}
            </li>
          {/each}
        </ul>
      {:else}
        <p class="palette-empty">{items.length ? "Nothing matches" : "Loading…"}</p>
      {/if}
    </div>
  </div>
{/if}
