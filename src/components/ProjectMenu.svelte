<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount, untrack } from "svelte";
  import { api, baseName, type EcosystemInfo, type RecentProject } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { CloseIcon, ECOSYSTEM_ICONS, OpenFolderIcon, OpenTabIcon } from "../lib/icons";
  import { popupOpened } from "uifussel/lib/popup";
  import { managerLabel, shortPath } from "../lib/projects";
  import { tabs, type ProjectTab } from "../lib/tabs.svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import ProjectAvatar from "./ProjectAvatar.svelte";

  /** The project menu of a window tab: open a folder, or switch the tab to a recent project. */
  let { tab: forTab, x, y, onClose }: { tab: ProjectTab; x: number; y: number; onClose: () => void } = $props();

  // The menu outlives its prop: picking an entry closes it before the opening finishes.
  const tab = untrack(() => forTab);

  let found = $state<Record<string, RecentProject>>({});
  let root = $state<HTMLDivElement>();

  const current = $derived(tab.state);
  const recent = $derived((app.settings.recentProjects ?? []).filter((p) => p !== current?.root).slice(0, 15));
  const openRoots = $derived(new Set(tabs.list.map((t) => t.state?.root)));

  onMount(() => popupOpened(() => onClose()));

  onMount(() => {
    api.recentProjects().then(
      (list) => (found = Object.fromEntries(list.map((r) => [r.root, r]))),
      () => {},
    );
  });

  const pick = (f: () => void) => () => {
    onClose();
    f();
  };

  const openFolder = (into: ProjectTab | "new") => async () => {
    const dir = await open({ directory: true, title: into === "new" ? "Open project in a new tab" : "Open project" });
    if (typeof dir === "string") tabs.open(dir, into);
  };
</script>

<svelte:window
  onmousedown={(e) => root?.contains(e.target as Node) || (e.target as Element).closest(".window-tab-icon") || onClose()}
  onkeydown={(e) => e.key === "Escape" && onClose()}
  onblur={onClose}
  onresize={onClose}
/>

{#snippet entry(path: string, ecosystems: EcosystemInfo[], isCurrent: boolean, missing: boolean, onClick: () => void)}
  {@const color = app.styleOf(path)?.color}
  <button
    class="project-entry{isCurrent ? ' current' : ''}{missing ? ' missing' : ''}"
    class:tinted={!!color}
    style:--project-color={color || null}
    title={path}
    onclick={onClick}
    disabled={missing}
  >
    <ProjectAvatar name={baseName(path)} {path} />
    <span class="project-entry-text">
      <span class="project-entry-name">
        {baseName(path)}
        {#if !isCurrent && openRoots.has(path)}<span class="welcome-project-open">open</span>{/if}
      </span>
      <span class="project-entry-path ellipsis">{missing ? `${shortPath(path)} (not found)` : shortPath(path)}</span>
    </span>
    {#each ecosystems as info (info.kind)}
      <span class="toolbar-manager {info.kind}"><Icon of={ECOSYSTEM_ICONS[info.kind]} size={12} />{managerLabel(info)}</span>
    {/each}
  </button>
{/snippet}

<div class="popup project-popover" bind:this={root} style:left="{x}px" style:top="{y}px">
  <button class="menu-action" onclick={pick(openFolder(tab))}>
    <Icon of={OpenFolderIcon} /> Open…
  </button>
  <button class="menu-action" onclick={pick(openFolder("new"))}>
    <Icon of={OpenTabIcon} /> Open in New Tab…
  </button>
  <div class="menu-separator"></div>
  <button class="menu-action" onclick={pick(() => tabs.close(tab))}>
    <Icon of={CloseIcon} /> Close Tab
  </button>
  {#if current}
    <div class="menu-separator"></div>
    <div class="menu-section">Open in this tab</div>
    {@render entry(current.root, current.project.ecosystems, true, false, onClose)}
  {/if}
  {#if recent.length > 0}
    <div class="menu-separator"></div>
    <div class="menu-section">Recent Projects</div>
    {#each recent as path (path)}
      {@render entry(path, found[path]?.ecosystems ?? [], false, found[path]?.exists === false, pick(() => tabs.open(path, tab)))}
    {/each}
  {/if}
</div>
