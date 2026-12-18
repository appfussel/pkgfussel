<script lang="ts" module>
  /** One rectangle: a leaf has a size, a group the sizes of its children. */
  export type TreeNode = { id: string; name: string; detail?: string; size: number; children?: TreeNode[] };

  function sizeOf(n: TreeNode): number {
    return n.children?.length ? n.children.reduce((s, c) => s + sizeOf(c), 0) : n.size;
  }
</script>

<script lang="ts">
  import { hierarchy, treemap, treemapSquarify, type HierarchyRectangularNode } from "d3-hierarchy";
  import { formatBytes } from "../lib/format";
  import { ChevronRight } from "../lib/icons";
  import Icon from "uifussel/components/Icon.svelte";

  /** A zoomable treemap: two levels at a time, a click goes into a group, the breadcrumb out again. */
  let { root }: { root: TreeNode } = $props();

  const COLORS = ["blue", "mauve", "peach", "green", "teal", "pink", "yellow", "sapphire", "lavender", "red", "flamingo", "maroon", "sky"];
  const HEADER = 18;

  let width = $state(0);
  let height = $state(0);
  /** The groups zoomed into, outermost first. */
  let path = $state<TreeNode[]>([]);
  let hovered = $state<{ node: HierarchyRectangularNode<TreeNode>; x: number; y: number } | null>(null);
  let box = $state<HTMLDivElement>();

  // A new tree (another workspace or mode) starts at the top again.
  $effect(() => {
    void root;
    path = [];
  });

  const focus = $derived(path.at(-1) ?? root);

  const cells = $derived.by(() => {
    if (width < 10 || height < 10) return [];
    const tree = hierarchy(focus, (d) => d.children)
      .sum((d) => (d.children?.length ? 0 : d.size))
      .sort((a, b) => (b.value ?? 0) - (a.value ?? 0));
    const laid = treemap<TreeNode>()
      .tile(treemapSquarify)
      .size([width, height])
      .paddingInner(2)
      .paddingOuter(2)
      .paddingTop((d) => (d.depth === 1 && d.children ? HEADER : 2))
      .round(true)(tree);
    return laid.descendants().filter((d) => d.depth >= 1 && d.depth <= 2 && d.x1 - d.x0 >= 1 && d.y1 - d.y0 >= 1);
  });

  /** The colour of a cell: that of its group at the top of the view. */
  const colorOf = (d: HierarchyRectangularNode<TreeNode>) => {
    const top = d.depth === 1 ? d : d.parent!;
    const index = top.parent?.children?.indexOf(top) ?? 0;
    return `var(--ctp-${COLORS[index % COLORS.length]})`;
  };

  const label = (text: string, w: number) => {
    const fits = Math.floor((w - 8) / 6.5);
    if (fits < 3) return "";
    return text.length <= fits ? text : `${text.slice(0, fits - 1)}…`;
  };

  const zoomable = (d: HierarchyRectangularNode<TreeNode>) => !!d.data.children?.length;

  const zoomInto = (d: HierarchyRectangularNode<TreeNode>) => {
    // A cell of the second level goes in through its group.
    const chain = d.ancestors().reverse().slice(1).map((a) => a.data).filter((n) => n.children?.length);
    if (chain.length) path = [...path, ...chain];
    hovered = null;
  };

  const zoomOut = (to = path.length - 1) => {
    path = path.slice(0, Math.max(0, to));
    hovered = null;
  };

  const hover = (e: MouseEvent, node: HierarchyRectangularNode<TreeNode>) => {
    const r = box!.getBoundingClientRect();
    hovered = { node, x: e.clientX - r.left, y: e.clientY - r.top };
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if ((e.key === "Escape" || e.key === "Backspace") && path.length) {
      e.preventDefault();
      zoomOut();
    }
  };
</script>

<div class="treemap">
  <nav class="treemap-crumbs" aria-label="Zoom">
    <button class="link" disabled={!path.length} onclick={() => zoomOut(0)}>{root.name}</button>
    {#each path as p, i (p.id)}
      <Icon of={ChevronRight} />
      <button class="link" disabled={i === path.length - 1} onclick={() => zoomOut(i + 1)}>{p.name}</button>
    {/each}
    <span class="spacer"></span>
    <span class="muted small-text">{formatBytes(sizeOf(focus))}</span>
  </nav>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="treemap-box"
    bind:this={box}
    bind:clientWidth={width}
    bind:clientHeight={height}
    tabindex="0"
    role="group"
    aria-label="Treemap of {focus.name}; Escape zooms out"
    onkeydown={onKeyDown}
    onmouseleave={() => (hovered = null)}
  >
    <svg {width} {height} role="presentation">
      {#each cells as d (d.data.id)}
        {@const w = d.x1 - d.x0}
        {@const h = d.y1 - d.y0}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <g
          class="treemap-cell depth-{d.depth}"
          class:zoomable={zoomable(d)}
          transform="translate({d.x0},{d.y0})"
          style:--cell={colorOf(d)}
          role={d.depth === 1 && zoomable(d) ? "button" : "presentation"}
          tabindex={d.depth === 1 && zoomable(d) ? 0 : undefined}
          aria-label={d.depth === 1 ? `${d.data.name}, ${formatBytes(d.value ?? 0)}` : undefined}
          onclick={(e) => {
            e.stopPropagation();
            if (zoomable(d) || (d.depth === 2 && d.parent && zoomable(d.parent))) zoomInto(zoomable(d) ? d : d.parent!);
          }}
          onkeydown={(e) => e.key === "Enter" && zoomable(d) && zoomInto(d)}
          onmousemove={(e) => hover(e, d)}
        >
          <rect width={w} height={h} rx="3" />
          {#if d.depth === 1 && d.children}
            <text x="5" y="13">{label(`${d.data.name} · ${formatBytes(d.value ?? 0)}`, w)}</text>
          {:else if h >= 16}
            <text x="5" y="13">{label(d.data.name, w)}</text>
            {#if h >= 30}<text class="treemap-size" x="5" y="27">{label(formatBytes(d.value ?? 0), w)}</text>{/if}
          {/if}
        </g>
      {/each}
    </svg>
    {#if hovered}
      {@const d = hovered.node}
      <div class="treemap-tip" style:left="{Math.min(hovered.x + 14, width - 240)}px" style:top="{Math.min(hovered.y + 14, height - 70)}px">
        <strong>{d.data.name}</strong>
        {#if d.data.detail}<span class="muted">{d.data.detail}</span>{/if}
        <span>{formatBytes(d.value ?? 0)}{#if d.children}<span class="muted"> · {d.children.length} parts</span>{/if}</span>
        <span class="muted small-text">{(((d.value ?? 0) / (sizeOf(focus) || 1)) * 100).toFixed(1)} % of {focus.name}</span>
      </div>
    {/if}
  </div>
</div>

