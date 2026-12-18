<script lang="ts">
  import Modal from "uifussel/components/Modal.svelte";

  let { root, onClose }: { root: string; onClose: (trusted: boolean) => void } = $props();
</script>

<Modal title="Trust this project?" onClose={() => onClose(false)}>
  <p>
    <strong>{root}</strong>
  </p>
  <p class="dialog-text">
    Reading the project needs no trust. Installing, updating or removing packages runs its package manager, and with it the install scripts of the
    project and of every dependency. Only trust projects whose contents you know.
  </p>
  {#snippet footer()}
    <button onclick={() => onClose(false)}>Stay restricted</button>
    <button class="primary" onclick={() => onClose(true)}>Trust project</button>
  {/snippet}
</Modal>
