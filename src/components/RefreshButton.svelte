<script lang="ts">
  import { RefreshIcon } from "../lib/icons";
  import Icon from "./Icon.svelte";

  /**
   * The Refresh button of a view: the icon turns until the reload is done, at least for a moment,
   * so a click that changes nothing still shows that it did something. `busy` turns it too, for a
   * reload that did not start here.
   */
  let { onclick, busy = false, title = "Refresh" }: { onclick: () => unknown; busy?: boolean; title?: string } = $props();

  let clicked = $state(false);

  const click = async () => {
    if (clicked) return;
    clicked = true;
    const minimum = new Promise((resolve) => setTimeout(resolve, 500));
    try {
      await Promise.all([onclick(), minimum]);
    } finally {
      clicked = false;
    }
  };
</script>

<button class="icon refresh-button" class:turning={clicked || busy} {title} onclick={click}>
  <Icon of={RefreshIcon} />
</button>
