<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    onClose,
    children,
    footer,
    wide,
  }: {
    title: string;
    onClose: () => void;
    children: Snippet;
    footer?: Snippet;
    wide?: boolean | "full";
  } = $props();

  const size = $derived(wide === "full" ? "modal full" : wide ? "modal wide" : "modal");
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onmousedown={(e) => e.target === e.currentTarget && onClose()}>
  <div class={size} role="dialog" aria-label={title}>
    <header class="modal-header">
      <span>{title}</span>
      <button class="icon" onclick={onClose} aria-label="Close">×</button>
    </header>
    <div class="pane modal-body">{@render children()}</div>
    {#if footer}<footer class="modal-footer">{@render footer()}</footer>{/if}
  </div>
</div>
