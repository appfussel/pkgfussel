<script lang="ts">
  import Icon from "uifussel/components/Icon.svelte";
  import { SearchIcon, WorkspacesIcon } from "../lib/icons";
  import { selectedInView } from "../lib/inView";
  import { useProject } from "../lib/project.svelte";

  /** The workspaces of a monorepo, root first; picking one shows its packages. */
  const project = useProject();
  let filter = $state("");

  const shown = $derived(
    project.workspaces.filter((w) => {
      const q = filter.trim().toLowerCase();
      return !q || w.name.toLowerCase().includes(q) || w.path.toLowerCase().includes(q);
    }),
  );

  let list = $state<HTMLUListElement>();

  const step = (by: number) => {
    const at = shown.findIndex((w) => w.path === project.workspace);
    const next = shown[Math.min(shown.length - 1, Math.max(0, Number.isFinite(by) ? at + by : by > 0 ? shown.length - 1 : 0))];
    if (next) project.select(next.path);
    selectedInView(list);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") step(e.key === "ArrowDown" ? 1 : -1);
    else if (e.key === "Home" || e.key === "End") step(e.key === "Home" ? -Infinity : Infinity);
    else return;
    e.preventDefault();
  };
</script>

<aside class="entry-pane">
  <label class="search-box entry-search">
    <Icon of={SearchIcon} />
    <input placeholder="Filter workspaces" bind:value={filter} onkeydown={(e) => e.key === "Escape" && (filter = "")} />
  </label>
  <ul bind:this={list} class="list entry-list" role="listbox" tabindex="0" onkeydown={onKeyDown} aria-label="Workspaces">
    {#each shown as w (w.path)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        class="entry-row{w.path === project.workspace ? ' selected' : ''}"
        role="option"
        aria-selected={w.path === project.workspace}
        title={w.dir}
        onclick={() => project.select(w.path)}
      >
        <span class="entry-icon"><Icon of={WorkspacesIcon} size={14} /></span>
        <span class="ellipsis entry-text">{w.name}</span>
        <span class="ellipsis entry-meta">{w.path === "." ? "root" : w.path}</span>
      </li>
    {:else}
      <li class="entry-empty">No workspace matches</li>
    {/each}
  </ul>
</aside>
