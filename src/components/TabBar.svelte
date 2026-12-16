<script lang="ts">
  import { contextMenu } from "../lib/contextMenu.svelte";
  import { CloseIcon, CopyIcon, FolderIcon, GearIcon, HomeIcon, PlusIcon, ProjectSettingsIcon } from "../lib/icons";
  import { tabs, type ProjectTab } from "../lib/tabs.svelte";
  import { app } from "../lib/app.svelte";
  import Icon from "./Icon.svelte";
  import ProjectAvatar from "./ProjectAvatar.svelte";
  import ProjectMenu from "./ProjectMenu.svelte";

  /** The open projects as tabs above the window; middle click closes one, its icon switches its project. */
  let menu = $state<{ tab: ProjectTab; x: number; y: number } | null>(null);

  function showMenu(tab: ProjectTab, el: HTMLElement) {
    const r = el.closest(".window-tab")!.getBoundingClientRect();
    tabs.select(tab);
    menu = { tab, x: Math.max(4, Math.min(r.left, window.innerWidth - 464)), y: r.bottom + 4 };
  }

  const colorOf = (tab: ProjectTab) => (tab.state ? app.styleOf(tab.state.root)?.color : undefined);

  const closeAll = (keep: (t: ProjectTab, i: number) => boolean) => tabs.list.filter((t, i) => !keep(t, i)).forEach((t) => tabs.close(t));

  const tabMenu = (e: MouseEvent, tab: ProjectTab) => {
    const el = e.currentTarget as HTMLElement;
    const at = tabs.list.indexOf(tab);
    const root = tab.state?.root;
    contextMenu.open(e, [
      { label: "Change Project…", icon: FolderIcon, run: () => showMenu(tab, el) },
      {
        label: "Project Settings",
        icon: ProjectSettingsIcon,
        disabled: !tab.state && "No project",
        run: () => {
          tabs.select(tab);
          tab.state?.show("settings");
        },
      },
      { label: "New Tab", icon: PlusIcon, run: () => tabs.add() },
      { label: "Copy Path", icon: CopyIcon, disabled: !root && "No project", run: () => root && navigator.clipboard.writeText(root) },
      "separator",
      { label: "Close Tab", icon: CloseIcon, run: () => tabs.close(tab) },
      { label: "Close Other Tabs", disabled: tabs.list.length < 2 && "Only tab", run: () => closeAll((t) => t === tab) },
      { label: "Close Tabs to the Right", disabled: at === tabs.list.length - 1 && "Last tab", run: () => closeAll((_, i) => i <= at) },
    ]);
  };
</script>

<nav class="window-tabs" aria-label="Open projects">
  {#each tabs.list as tab (tab.key)}
    {@const state = tab.state}
    <div
      class="window-tab{tab === tabs.active && !tabs.settings ? ' active' : ''}"
      class:tinted={!!colorOf(tab)}
      style:--project-color={colorOf(tab) || null}
      role="tab"
      tabindex="-1"
      aria-selected={tab === tabs.active}
      title={state?.root ?? "Start screen"}
      onmousedown={(e) => e.button === 0 && tabs.select(tab)}
      onauxclick={(e) => e.button === 1 && tabs.close(tab)}
      onkeydown={(e) => e.key === "Enter" && tabs.select(tab)}
      oncontextmenu={(e) => tabMenu(e, tab)}
    >
      <button
        class="window-tab-icon{menu?.tab === tab ? ' active' : ''}"
        title="Change project"
        onmousedown={(e) => e.stopPropagation()}
        onclick={(e) => (menu?.tab === tab ? (menu = null) : showMenu(tab, e.currentTarget))}
      >
        {#if state}<ProjectAvatar name={state.project.name} path={state.root} size={16} />{:else}<Icon of={HomeIcon} size={14} />{/if}
      </button>
      <span class="ellipsis window-tab-name">{state?.project.name ?? "New Tab"}</span>
      <button class="window-tab-close" title="Close Tab (Ctrl+W)" onmousedown={(e) => e.stopPropagation()} onclick={() => tabs.close(tab)}>
        <Icon of={CloseIcon} />
      </button>
    </div>
  {/each}
  <button class="icon window-tab-add" title="New Tab (Ctrl+T)" onclick={() => tabs.add()}><Icon of={PlusIcon} /></button>
  <span class="spacer"></span>
  <button class="window-settings{tabs.settings ? ' active' : ''}" title="Settings (Ctrl+,)" onclick={() => (tabs.settings = !tabs.settings)}>
    <Icon of={GearIcon} size={14} />
    Settings
  </button>
</nav>
{#if menu}
  {#key menu}
    <ProjectMenu tab={menu.tab} x={menu.x} y={menu.y} onClose={() => (menu = null)} />
  {/key}
{/if}
