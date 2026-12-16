<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { CloseIcon, CopyIcon, MaximizeIcon, MinusIcon } from "../lib/icons";
  import Icon from "./Icon.svelte";

  /** Minimize, maximize and close, in place of the system frame the window goes without. */
  let { maximized = $bindable(false) }: { maximized?: boolean } = $props();

  const win = getCurrentWindow();

  onMount(() => {
    const check = () => win.isMaximized().then((m) => (maximized = m), () => {});
    check();
    const unlisten = win.onResized(check);
    return () => void unlisten.then((stop) => stop());
  });
</script>

<div class="window-controls">
  <button title="Minimize" onclick={() => win.minimize()}><Icon of={MinusIcon} size={14} /></button>
  <button title={maximized ? "Restore" : "Maximize"} onclick={() => win.toggleMaximize()}>
    {#if maximized}<Icon of={CopyIcon} size={12} />{:else}<Icon of={MaximizeIcon} size={12} />{/if}
  </button>
  <button class="window-close" title="Close" onclick={() => win.close()}><Icon of={CloseIcon} size={12} /></button>
</div>
