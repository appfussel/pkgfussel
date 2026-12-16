<script lang="ts">
  import { app } from "../lib/app.svelte";

  // A quick action is over before it is worth a card.
  let running = $state<string | null>(null);
  $effect(() => {
    const label = app.busy;
    if (!label) {
      running = null;
      return;
    }
    const timer = setTimeout(() => (running = label), 400);
    return () => clearTimeout(timer);
  });
</script>

<div class="toasts">
  {#each app.toasts as t (t.id)}
    <div class="toast {t.kind}">
      <span class="toast-text">{t.text}</span>
      {#each t.actions as a (a.label)}
        <button
          class="link"
          onclick={() => {
            app.dismiss(t.id);
            a.run();
          }}
        >
          {a.label}
        </button>
      {/each}
      <button class="icon" onclick={() => app.dismiss(t.id)} aria-label="Dismiss">×</button>
    </div>
  {/each}
  {#if running}
    <div class="toast busy" role="status">
      <span class="spinner"></span>
      <span class="toast-text">{running}…</span>
      {#if app.progress}
        <progress max={app.progress.total} value={app.progress.done}></progress>
        <span class="muted small-text">{app.progress.done} / {app.progress.total}</span>
      {/if}
      <button class="link" onclick={app.cancel}>Cancel</button>
    </div>
  {/if}
</div>
