<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import Icon from "uifussel/components/Icon.svelte";
  import ProjectAvatar from "../components/ProjectAvatar.svelte";
  import logo from "../../src-tauri/icons/icon.svg";
  import { api, baseName, type RecentProject } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { contextMenu } from "uifussel/lib/contextMenu.svelte";
  import { CloseIcon, CopyIcon, FolderIcon, OpenFolderIcon, OpenTabIcon, SearchIcon, WorkspacesIcon } from "../lib/icons";
  import { managerLabel, shortPath } from "../lib/projects";
  import { shortcuts } from "../lib/shortcuts.svelte";
  import { tabs } from "../lib/tabs.svelte";

  /** `dropping` is set while a folder is dragged over the window. */
  let { onOpen, dropping = false }: { onOpen: (path: string) => void; dropping?: boolean } = $props();

  let found = $state<Record<string, RecentProject>>({});
  let filter = $state("");

  const recent = $derived(app.settings.recentProjects ?? []);
  const shown = $derived(recent.filter((p) => p.toLowerCase().includes(filter.toLowerCase())));
  const openRoots = $derived(new Set(tabs.list.map((t) => t.state?.root)));

  $effect(() => {
    if (recent.length === 0) return;
    api.recentProjects().then(
      (list) => (found = Object.fromEntries(list.map((r) => [r.root, r]))),
      () => {},
    );
  });

  const missing = (path: string) => found[path]?.exists === false;

  const openFolder = async () => {
    const dir = await open({ directory: true, title: "Open project" });
    if (typeof dir === "string") onOpen(dir);
  };

  const forget = (path: string) => app.saveSettings({ ...app.settings, recentProjects: recent.filter((p) => p !== path) });

  const menu = (e: MouseEvent, path: string) =>
    contextMenu.open(e, [
      { label: "Open", icon: FolderIcon, disabled: missing(path) && "Folder not found", run: () => onOpen(path) },
      { label: "Open in New Tab", icon: OpenTabIcon, disabled: missing(path) && "Folder not found", run: () => tabs.open(path, "new") },
      { label: "Copy Path", icon: CopyIcon, run: () => navigator.clipboard.writeText(path) },
      "separator",
      { label: "Remove from List", icon: CloseIcon, run: () => forget(path) },
    ]);
</script>

<div class="welcome">
  <div class="welcome-box">
    <header class="welcome-hero">
      <img class="welcome-logo" src={logo} alt="" />
      <div>
        <h1>pkgfussel</h1>
        <p>A small client for your package managers.</p>
      </div>
    </header>

    <div class="welcome-actions">
      <button class="welcome-action" onclick={openFolder} title={shortcuts.title("Open a project folder", "openProject")}>
        <span class="welcome-action-icon"><Icon of={OpenFolderIcon} size={18} /></span>
        <span class="welcome-action-title">Open</span>
        <span class="welcome-action-text">A project folder with a package.json, Cargo.toml, composer.json, pom.xml or Gradle build</span>
      </button>
      <div class="welcome-action welcome-drop{dropping ? ' active' : ''}">
        <span class="welcome-action-icon"><Icon of={FolderIcon} size={18} /></span>
        <span class="welcome-action-title">Drop</span>
        <span class="welcome-action-text">{dropping ? "Let go to open it" : "Drag a folder onto the window"}</span>
      </div>
    </div>

    {#if recent.length > 0}
      <section class="welcome-recent">
        <div class="welcome-recent-head">
          <h2>Recent</h2>
          {#if recent.length > 5}
            <label class="search-box welcome-filter">
              <Icon of={SearchIcon} size={14} />
              <input placeholder="Filter" bind:value={filter} onkeydown={(e) => e.key === "Escape" && (filter = "")} />
            </label>
          {/if}
        </div>
        <ul class="welcome-recent-list">
          {#each shown as path (path)}
            <li>
              <button
                class="welcome-project{missing(path) ? ' missing' : ''}"
                class:tinted={!!app.styleOf(path)?.color}
                style:--project-color={app.styleOf(path)?.color || null}
                disabled={missing(path)}
                title={path}
                onclick={() => onOpen(path)}
                oncontextmenu={(e) => menu(e, path)}
              >
                <ProjectAvatar name={baseName(path)} {path} size={28} />
                <span class="welcome-project-text">
                  <span class="welcome-project-name">
                    {baseName(path)}
                    {#if openRoots.has(path)}<span class="welcome-project-open">open</span>{/if}
                  </span>
                  <span class="ellipsis welcome-project-path">{missing(path) ? `${shortPath(path)} (not found)` : shortPath(path)}</span>
                </span>
                {#each found[path]?.ecosystems ?? [] as info (info.kind)}
                  <span class="welcome-project-badge" title={info.hasWorkspaces ? "With workspaces" : undefined}>
                    {#if info.hasWorkspaces}<Icon of={WorkspacesIcon} size={13} />{/if}
                    <span>{managerLabel(info)}</span>
                  </span>
                {/each}
              </button>
              <button class="welcome-project-forget icon" title="Remove from list" onclick={() => forget(path)}>
                <Icon of={CloseIcon} size={14} />
              </button>
            </li>
          {:else}
            <p class="welcome-empty">No project matches</p>
          {/each}
        </ul>
      </section>
    {/if}

    <footer class="welcome-keys">
      {#each [["Open project", "openProject"], ["Find action", "palette"], ["New tab", "newTab"], ["Settings", "settings"]] as const as [label, id] (id)}
        {#if shortcuts.get(id)}
          <span>{label} <kbd>{shortcuts.get(id)}</kbd></span>
        {/if}
      {/each}
    </footer>
  </div>
</div>
