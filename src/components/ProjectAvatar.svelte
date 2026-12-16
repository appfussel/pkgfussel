<script lang="ts" module>
  const COLORS = ["blue", "mauve", "peach", "yellow", "green", "sapphire", "red", "lavender"].map((c) => `var(--ctp-${c})`);

  /** Up to two letters from a project name: `pkg-fussel` → `PF`, `pkgfussel` → `P`. */
  export function initials(name: string): string {
    const words = name
      .replace(/([a-z])([A-Z])/g, "$1 $2")
      .split(/[\s\-_.@/]+/)
      .filter(Boolean);
    return words
      .slice(0, 2)
      .map((w) => w[0].toUpperCase())
      .join("");
  }

  function color(name: string): string {
    let h = 0;
    for (const c of name) h = (h * 31 + c.charCodeAt(0)) | 0;
    return COLORS[Math.abs(h) % COLORS.length];
  }
</script>

<script lang="ts">
  import type { ProjectStyle } from "../lib/api";
  import { app } from "../lib/app.svelte";

  /** The project's picture, or its initials; `style` overrides the saved look of `path`. */
  let { name, path, style, size = 22 }: { name: string; path?: string; style?: ProjectStyle; size?: number } = $props();

  const look = $derived(style ?? (path ? app.styleOf(path) : undefined));
</script>

<span
  class="project-avatar"
  style:background={look?.background || (look?.image ? "transparent" : color(name))}
  style:width="{size}px"
  style:height="{size}px"
  style:font-size="{size * 0.48}px"
>
  {#if look?.image}
    <img src={look.image} alt="" />
  {:else}
    {initials(name) || "?"}
  {/if}
</span>
