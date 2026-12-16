<script lang="ts">
  import { dialogs } from "../lib/dialogs.svelte";
</script>

{#each dialogs.open as d (d.id)}
  <div><d.component {...d.props} /></div>
{/each}
