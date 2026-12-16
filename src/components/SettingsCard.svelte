<script lang="ts" module>
  import { stored } from "../lib/stored.svelte";

  /** Which cards are folded, by id; the ones not listed use their default. */
  const folded = stored<Record<string, boolean>>("settings.folded", {});
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import { ChevronRight, type IconType } from "../lib/icons";
  import Icon from "./Icon.svelte";

  /** A Settings section whose header folds it away; remembered across starts. */
  let {
    id,
    title,
    icon,
    collapsed = false,
    actions,
    children,
  }: { id: string; title: string; icon: IconType; collapsed?: boolean; actions?: Snippet; children: Snippet } = $props();

  const open = $derived(!(folded.value[id] ?? collapsed));
  const toggle = () => (folded.value = { ...folded.value, [id]: open });
</script>

<section class="settings-card{open ? '' : ' folded'}">
  <h2>
    <button class="settings-card-toggle" aria-expanded={open} onclick={toggle}>
      <span class="settings-card-chevron"><Icon of={ChevronRight} /></span>
      <Icon of={icon} />
      {title}
    </button>
    {#if actions && open}{@render actions()}{/if}
  </h2>
  {#if open}{@render children()}{/if}
</section>
