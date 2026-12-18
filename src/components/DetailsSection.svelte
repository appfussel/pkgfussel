<script lang="ts" module>
  import { stored } from "uifussel/lib/stored.svelte";

  /** Shared by every package, so a closed section stays closed while browsing. */
  const closed = stored<string[]>("details.closed", []);
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import { ChevronDown, ChevronRight } from "../lib/icons";
  import Icon from "uifussel/components/Icon.svelte";

  let { id, head, children }: { id: string; head: Snippet; children: Snippet } = $props();

  const open = $derived(!closed.value.includes(id));
  const toggle = () => (closed.value = open ? [...closed.value, id] : closed.value.filter((x) => x !== id));
</script>

<section class="details-section" class:closed={!open}>
  <h3>
    <button class="details-section-toggle" aria-expanded={open} onclick={toggle}>
      <Icon of={open ? ChevronDown : ChevronRight} />
      {@render head()}
    </button>
  </h3>
  {#if open}{@render children()}{/if}
</section>
