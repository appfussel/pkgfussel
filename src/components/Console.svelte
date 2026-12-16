<script lang="ts">
  import { app } from "../lib/app.svelte";

  let { onClose }: { onClose: () => void } = $props();
  let end: HTMLDivElement;

  $effect(() => {
    void app.consoleLines.length;
    end.scrollIntoView({ block: "end" });
  });
</script>

<section class="pane console">
  <header class="panel-header">
    <span>Console</span>
    <span class="spacer"></span>
    <button class="small" onclick={app.clearConsole}>Clear</button>
    <button class="icon" onclick={onClose} aria-label="Close console">×</button>
  </header>
  <div class="console-lines">
    {#each app.consoleLines as l (l.id)}
      <div class="console-line {l.kind}">
        <span class="console-time">{new Date(l.time).toLocaleTimeString()}</span>
        <span>{l.kind === "action" ? `▶ ${l.text}` : l.text}</span>
      </div>
    {/each}
    <div bind:this={end}></div>
  </div>
</section>
