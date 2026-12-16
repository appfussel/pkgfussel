<script lang="ts">
  import { contextMenu } from "../lib/contextMenu.svelte";
  import Icon from "./Icon.svelte";

  const menu = $derived(contextMenu.menu);
  // Labels line up when some items have an icon and others not.
  const hasIcons = $derived(!!menu?.items.some((item) => item !== "separator" && item.icon));
  const height = $derived(menu ? Math.min(menu.items.length * 28 + 8, menu.maxHeight ?? Infinity) : 0);
</script>

<svelte:window onmousedown={() => menu && contextMenu.close()} onblur={() => menu && contextMenu.close()} onkeydown={(e) => menu && e.key === "Escape" && contextMenu.close()} />

{#if menu}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul
    class="popup menu context-menu"
    style:left="{Math.min(menu.x, window.innerWidth - 240)}px"
    style:top="{Math.max(4, Math.min(menu.y, window.innerHeight - height - 4))}px"
    style:max-height={menu.maxHeight ? `${menu.maxHeight}px` : null}
    class:scrolls={!!menu.maxHeight}
    onmousedown={(e) => e.stopPropagation()}
  >
    {#each menu.items as item, i (i)}
      {#if item === "separator"}
        <li class="separator"></li>
      {:else}
        {@const why = typeof item.disabled === "string" ? item.disabled : null}
        <li>
          <button
            disabled={!!item.disabled}
            title={why}
            class={item.danger ? "danger-text" : undefined}
            onmouseenter={item.preview}
            onclick={() => {
              contextMenu.close(true);
              item.run();
            }}
          >
            {#if hasIcons}<span class="menu-icon">{#if item.icon}<Icon of={item.icon} />{/if}</span>{/if}
            {item.label}
            {#if why}<span class="menu-reason">{why}</span>{/if}
          </button>
        </li>
      {/if}
    {/each}
  </ul>
{/if}
