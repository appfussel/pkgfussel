<script lang="ts">
  import { CloseIcon } from "../lib/icons";
  import Icon from "uifussel/components/Icon.svelte";

  /** A short list of texts as chips: × takes one out, Enter in the field adds one. */
  let {
    items,
    placeholder = "Add…",
    disabled = false,
    onChange,
  }: { items: string[]; placeholder?: string; disabled?: boolean; onChange: (items: string[]) => void } = $props();

  let next = $state("");

  const add = () => {
    const values = next
      .split(",")
      .map((s) => s.trim())
      .filter((s) => s && !items.includes(s));
    next = "";
    if (values.length) onChange([...items, ...values]);
  };
</script>

<div class="list-editor" class:disabled>
  {#each items as item, i (i)}
    <span class="list-chip">
      <span class="mono">{item}</span>
      <button class="icon" title="Remove {item}" {disabled} onclick={() => onChange(items.filter((_, j) => j !== i))}><Icon of={CloseIcon} /></button>
    </span>
  {/each}
  <input
    {placeholder}
    {disabled}
    bind:value={next}
    spellcheck="false"
    onkeydown={(e) => {
      if (e.key === "Enter" || e.key === ",") {
        e.preventDefault();
        add();
      }
    }}
    onblur={add}
  />
</div>
