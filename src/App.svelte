<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import CommandPalette from "./components/CommandPalette.svelte";
  import ContextMenuHost from "uifussel/components/ContextMenuHost.svelte";
  import DialogHost from "uifussel/components/DialogHost.svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import AppShell from "uifussel/components/AppShell.svelte";
  import { shell } from "uifussel/lib/shell.svelte";
  import TabBar from "./components/TabBar.svelte";
  import Toasts from "./components/Toasts.svelte";
  import { api } from "./lib/api";
  import { app } from "./lib/app.svelte";
  import { dialogs } from "uifussel/lib/dialogs.svelte";
  import { CloseIcon, GearIcon, InfoIcon, ProjectSettingsIcon } from "./lib/icons";
  import { palette } from "./lib/palette.svelte";
  import { shortcuts, type ShortcutId } from "./lib/shortcuts.svelte";
  import { tabs } from "./lib/tabs.svelte";
  import { checkForUpdates } from "./lib/updates";
  import ProjectWindow from "./views/ProjectWindow.svelte";
  import InfoView from "./views/InfoView.svelte";
  import SettingsView from "./views/SettingsView.svelte";
  import Welcome from "./views/Welcome.svelte";
  import logo from "../src-tauri/icons/icon.svg";

  /** Set while files are dragged over the window, for the start screen to light up its drop target. */
  let dropping = $state(false);

  onMount(() => {
    tabs.restore();
    api.getSettings().then((s) => {
      if (s.checkForUpdates !== false) checkForUpdates();
    });
    // Tauri hands over the paths; the page's own drop events do not have them.
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "enter" || payload.type === "over") dropping = true;
      else if (payload.type === "leave") dropping = false;
      else {
        dropping = false;
        // An empty tab takes the first folder, every other one gets its own tab.
        payload.paths.forEach((path, i) => tabs.open(path, i === 0 && !tabs.active.state && !tabs.page ? tabs.active : "new"));
      }
    });
    return () => void unlisten.then((stop) => stop());
  });

  const openProject = async () => {
    const dir = await open({ directory: true, title: "Open project" });
    if (typeof dir === "string") tabs.open(dir, tabs.active.state ? "new" : tabs.active);
  };

  const windowCommands: Partial<Record<ShortcutId, () => void>> = {
    openProject,
    newTab: () => tabs.add(),
    closeTab: () => tabs.close(tabs.active),
    nextTab: () => tabs.cycle(1),
    previousTab: () => tabs.cycle(-1),
    settings: () => (tabs.settings = !tabs.settings),
    palette: () => (palette.open = !palette.open),
    console: () => (shell.console = !shell.console),
  };
  const command = (id: ShortcutId) => windowCommands[id] ?? (tabs.page ? undefined : tabs.active.state?.commands.get(id));

  // Shift pressed twice, with nothing else in between, opens the palette (as in IntelliJ).
  const DOUBLE_SHIFT_MS = 400;
  let lastShift = 0;
  let shiftAlone = false;

  function onKeyUp(e: KeyboardEvent) {
    if (e.key !== "Shift" || !shiftAlone) return;
    shiftAlone = false;
    const now = e.timeStamp;
    if (now - lastShift > DOUBLE_SHIFT_MS) {
      lastShift = now;
      return;
    }
    lastShift = 0;
    if (dialogs.open.length > 0 || shortcuts.recording) return;
    palette.open = !palette.open;
  }

  function onKeyDown(e: KeyboardEvent) {
    // Shift as part of a combination or a capital letter does not count.
    shiftAlone = e.key === "Shift" && !e.repeat && !e.ctrlKey && !e.altKey && !e.metaKey;
    if (e.key !== "Shift") lastShift = 0;
    if (dialogs.open.length > 0 || shortcuts.recording || e.defaultPrevented) return;
    if (e.key === "Escape" && tabs.page) {
      tabs.page = null;
      return;
    }
    const id = shortcuts.match(e);
    // The palette's own keys go to its input; only its shortcut closes it again.
    if (palette.open && id !== "palette") return;
    const run = id && command(id);
    if (run) {
      e.preventDefault();
      run();
      return;
    }
    // Ctrl+1 to 8 pick a tab, Ctrl+9 the last one.
    if (e.ctrlKey && !e.altKey && !e.shiftKey && /^Digit[1-9]$/.test(e.code)) {
      e.preventDefault();
      const n = Number(e.code.slice(5));
      tabs.select(tabs.list[n === 9 ? tabs.list.length - 1 : Math.min(n, tabs.list.length) - 1]);
    } else if (e.key === "F5") {
      // The page itself must not reload.
      e.preventDefault();
    }
  }
</script>

<svelte:window onkeydown={onKeyDown} onkeyup={onKeyUp} onmousedown={() => ((lastShift = 0), (shiftAlone = false))} />

{#snippet titleActions()}
  <button class:active={tabs.info} title="Version, license and the packages pkgfussel is built with" onclick={() => (tabs.info = !tabs.info)}>
    <Icon of={InfoIcon} size={14} />
    Info
  </button>
  <button class:active={tabs.settings} title={shortcuts.title("Settings", "settings")} onclick={() => (tabs.settings = !tabs.settings)}>
    <Icon of={GearIcon} size={14} />
    Settings
  </button>
{/snippet}

{#snippet tabRow()}<TabBar />{/snippet}

{#snippet status()}
  {@const project = tabs.page ? null : tabs.active.state}
  {#if project}
    <button class="status-item" class:active={project.view === "settings"} title={shortcuts.title("Project Settings", "projectSettings")} onclick={project.toggleSettings}>
      <Icon of={ProjectSettingsIcon} size={14} />
      Project Settings
    </button>
  {/if}
  <span class="spacer"></span>
  {#if tabs.active.state && !tabs.page}<span class="status-item ellipsis" title={tabs.active.state.root}>{tabs.active.state.root}</span>{/if}
{/snippet}

<AppShell
  title="pkgfussel"
  {logo}
  actions={titleActions}
  tabs={tabRow}
  {status}
  consoleLines={app.consoleLines}
  onClearConsole={app.clearConsole}
  consoleTitle={shortcuts.title("Console", "console")}
>
  {#each tabs.list as tab (tab.key)}
    <div class="window-page" hidden={tab !== tabs.active || !!tabs.page}>
      {#if tab.state}
        {#key tab.state}
          <ProjectWindow projectState={tab.state} />
        {/key}
      {:else}
        <Welcome onOpen={(path) => tabs.open(path, tab)} dropping={dropping && tab === tabs.active} />
      {/if}
    </div>
  {/each}
  {#if tabs.settings}
    <div class="window-page settings-window">
      <div class="settings-window-header">
        <h2><Icon of={GearIcon} /> Settings</h2>
        <span class="spacer"></span>
        <button class="icon" title="Close (Esc)" onclick={() => (tabs.settings = false)}><Icon of={CloseIcon} size={14} /></button>
      </div>
      <SettingsView />
    </div>
  {:else if tabs.info}
    <div class="window-page settings-window">
      <div class="settings-window-header">
        <h2><Icon of={InfoIcon} /> Info</h2>
        <span class="spacer"></span>
        <button class="icon" title="Close (Esc)" onclick={() => (tabs.info = false)}><Icon of={CloseIcon} size={14} /></button>
      </div>
      <InfoView />
    </div>
  {/if}
</AppShell>
<DialogHost />
<ContextMenuHost />
<CommandPalette {command} />
<Toasts />
