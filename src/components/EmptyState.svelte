<script lang="ts">
  import type { Snippet } from "svelte";
  import type { IconType } from "../lib/icons";
  import Icon from "./Icon.svelte";

  /** What a list or pane shows when there is nothing in it: an icon, a line, a hint and an action. */
  let { icon, title, text, children }: { icon?: IconType; title: string; text?: string; children?: Snippet } = $props();
</script>

<div class="empty-state">
  {#if icon}<span class="empty-state-icon"><Icon of={icon} size={22} /></span>{/if}
  <p class="empty-state-title">{title}</p>
  {#if text}<p class="empty-state-text">{text}</p>{/if}
  {#if children}<div class="empty-state-actions">{@render children()}</div>{/if}
</div>
