<script lang="ts" module>
  const PALETTE = ["rosewater", "flamingo", "pink", "mauve", "red", "maroon", "peach", "yellow", "green", "teal", "sky", "sapphire", "blue", "lavender"].map(
    (c) => ({ name: c, value: `var(--ctp-${c})` }),
  );
  const LIGHT_DARK = [
    { name: "white", value: "#ffffff" },
    { name: "black", value: "#11111b" },
  ];
</script>

<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type ProjectStyle } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { CheckIcon, CloseIcon, FolderIcon } from "../lib/icons";
  import Icon from "uifussel/components/Icon.svelte";
  import ProjectAvatar from "./ProjectAvatar.svelte";

  /** Picture, avatar background and project color of one project; reports every change. */
  let { root, name, style, onChange }: { root: string; name: string; style: ProjectStyle; onChange: (style: ProjectStyle) => void } = $props();

  const image = $derived(style.image ?? "");
  const background = $derived(style.background ?? "");
  const color = $derived(style.color ?? "");

  const choose = async () => {
    const path = await open({ title: "Choose a picture", filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg", "svg"] }] });
    if (typeof path !== "string") return;
    const data = await app.run("Load picture", () => api.readImage(path));
    if (data) onChange({ ...style, image: data });
  };
</script>

{#snippet swatches(value: string, set: (v: string) => void, extra: { name: string; value: string }[], none: string)}
  <div class="style-swatches">
    <button class="style-swatch none{value === '' ? ' selected' : ''}" title={none} aria-label={none} onclick={() => set("")}>
      {#if value === ""}<Icon of={CheckIcon} size={14} />{/if}
    </button>
    {#each [...extra, ...PALETTE] as c (c.name)}
      <button
        class="style-swatch{value === c.value ? ' selected' : ''}"
        style:background={c.value}
        title={c.name}
        aria-label={c.name}
        onclick={() => set(c.value)}
      >
        {#if value === c.value}<Icon of={CheckIcon} size={14} />{/if}
      </button>
    {/each}
    <label class="style-swatch custom{value.startsWith('#') && !extra.some((c) => c.value === value) ? ' selected' : ''}" title="Custom color">
      <input type="color" value={value.startsWith("#") ? value : "#89b4fa"} oninput={(e) => set(e.currentTarget.value)} />
    </label>
  </div>
{/snippet}

<div class="style-editor">
  <div class="style-preview toolbar" class:tinted={!!color} style:--project-color={color || null}>
    <ProjectAvatar {name} {style} size={40} />
    <span class="style-preview-text">
      <strong>{name}</strong>
      <span>{root}</span>
    </span>
  </div>

  <section class="style-section">
    <h3>Picture</h3>
    <p>A PNG, JPEG or SVG shown instead of the initials.</p>
    <div class="style-row">
      <button class="with-icon" onclick={choose}><Icon of={FolderIcon} /> Choose…</button>
      {#if image}<button class="with-icon" onclick={() => onChange({ ...style, image: "" })}><Icon of={CloseIcon} /> Remove</button>{/if}
    </div>
  </section>

  <section class="style-section">
    <h3>Background</h3>
    <p>Behind the picture or the initials. Without one, a picture stays transparent.</p>
    {@render swatches(background, (v) => onChange({ ...style, background: v }), LIGHT_DARK, "Default")}
  </section>

  <section class="style-section">
    <h3>Project color</h3>
    <p>Tints the toolbar and the tab, so you see at a glance which project you are in.</p>
    {@render swatches(color, (v) => onChange({ ...style, color: v }), [], "None")}
  </section>
</div>
