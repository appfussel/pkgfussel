<script lang="ts">
  import Icon from "uifussel/components/Icon.svelte";
  import WindowTabs from "uifussel/components/WindowTabs.svelte";
  import { contextMenu } from "uifussel/lib/contextMenu.svelte";
  import { app } from "../lib/app.svelte";
  import { CloseIcon, CopyIcon, FolderIcon, HomeIcon, PlusIcon, ProjectSettingsIcon, ShowIcon } from "../lib/icons";
  import { shortcuts } from "../lib/shortcuts.svelte";
  import { tabs, type ProjectTab } from "../lib/tabs.svelte";
  import ProjectAvatar from "./ProjectAvatar.svelte";
  import ProjectMenu from "./ProjectMenu.svelte";

  /** The open projects as tabs below the title bar; right click has everything a tab can do. */
  let menu = $state<{ tab: ProjectTab; x: number; y: number } | null>(null);

  function showMenu(tab: ProjectTab, el: HTMLElement) {
    const r = el.getBoundingClientRect();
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
      {
        label: tab.iconOnly ? "Show Name" : "Show Icon Only",
        icon: ShowIcon,
        disabled: !tab.state && "No project",
        run: () => tabs.setIconOnly(tab, !tab.iconOnly),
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

<WindowTabs
  tabs={tabs.list}
  active={tabs.page ? null : tabs.active}
  key={(tab) => tab.key}
  label={(tab) => tab.state?.project.name ?? "New Tab"}
  tooltip={(tab) => tab.state?.root ?? "Start screen"}
  color={colorOf}
  iconOnly={(tab) => tab.iconOnly}
  onSelect={(tab) => tabs.select(tab)}
  onClose={(tab) => tabs.close(tab)}
  onMove={(tab, to) => tabs.move(tab, to)}
  onMenu={tabMenu}
  onAdd={() => tabs.add()}
  addTitle={shortcuts.title("New Tab", "newTab")}
  closeTitle={shortcuts.title("Close Tab", "closeTab")}
>
  {#snippet icon(tab)}
    {#if tab.state}<ProjectAvatar name={tab.state.project.name} path={tab.state.root} size={16} />{:else}<Icon of={HomeIcon} size={14} />{/if}
  {/snippet}
</WindowTabs>
{#if menu}
  {#key menu}
    <ProjectMenu tab={menu.tab} x={menu.x} y={menu.y} onClose={() => (menu = null)} />
  {/key}
{/if}
