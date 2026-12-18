<script lang="ts">
  import type { DependencyGraph, Severity } from "../lib/api";
  import { closure } from "../lib/graph";
  import { AuditIcon, ChevronDown, ChevronRight } from "../lib/icons";
  import Icon from "uifussel/components/Icon.svelte";
  import Self from "./DependencyTree.svelte";

  let {
    graph,
    node,
    risk,
    above = [],
  }: {
    graph: DependencyGraph;
    node: number;
    /** By node: the worst known vulnerability. */
    risk: Map<number, Severity>;
    /** The nodes on the way here, to stop at a cycle. */
    above?: number[];
  } = $props();

  let open = $state<Set<number>>(new Set());
  const deps = $derived(
    [...graph.nodes[node].deps].sort((a, b) => graph.nodes[a].name.localeCompare(graph.nodes[b].name)),
  );
  const toggle = (i: number) => {
    const next = new Set(open);
    if (!next.delete(i)) next.add(i);
    open = next;
  };
</script>

<ul class="dependency-tree">
  {#each deps as i (i)}
    {@const d = graph.nodes[i]}
    {@const cycle = above.includes(i) || i === node}
    {@const below = cycle ? 0 : closure(graph, i).size - 1}
    {@const severity = risk.get(i)}
    <li>
      <button class="dependency-row" disabled={!below} aria-expanded={below ? open.has(i) : undefined} onclick={() => toggle(i)}>
        <span class="dependency-chevron">{#if below}<Icon of={open.has(i) ? ChevronDown : ChevronRight} />{/if}</span>
        <span class="dependency-name">{d.name}</span>
        <span class="dependency-version">{d.version ?? ""}</span>
        {#if severity}
          <span class="dependency-risk severity-{severity}" title="Known vulnerability, the worst {severity}"><Icon of={AuditIcon} size={12} /></span>
        {/if}
        {#if cycle}
          <span class="dependency-note">circular</span>
        {:else if below}
          <span class="dependency-note">+{below}</span>
        {/if}
      </button>
      {#if below && open.has(i)}
        <Self {graph} node={i} {risk} above={[...above, node]} />
      {/if}
    </li>
  {/each}
</ul>
