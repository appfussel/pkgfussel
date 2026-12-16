<script lang="ts">
  import type { FormRequest, Values } from "../lib/dialogs.svelte";
  import Dropdown from "./Dropdown.svelte";
  import Modal from "./Modal.svelte";

  let { request, close }: { request: FormRequest; close: (v: Values | null) => void } = $props();

  const initialValues = (): Values => Object.fromEntries(request.fields.map((f) => [f.name, f.value ?? (f.type === "checkbox" ? false : "")]));
  let values = $state(initialValues());
  const submit = () => close(values);
</script>

<Modal title={request.title} onClose={() => close(null)}>
  <form
    class="form"
    onsubmit={(e) => {
      e.preventDefault();
      submit();
    }}
  >
    {#if request.text}<p class="dialog-text">{request.text}</p>{/if}
    {#each request.fields as f, i (f.name)}
      {#if f.type === "checkbox"}
        <label class="check">
          <input type="checkbox" bind:checked={values[f.name] as boolean} />
          {f.label}
        </label>
      {:else if f.type === "select"}
        {@const options = f.options}
        <div class="field">
          <span>{f.label}</span>
          <Dropdown
            value={String(values[f.name] ?? "")}
            options={options.map((o) => o.value)}
            labelOf={(v) => options.find((o) => o.value === v)?.label ?? v}
            onChange={(v) => (values[f.name] = v)}
            label={f.label}
          />
        </div>
      {:else if f.type === "textarea"}
        <label>
          <span>{f.label}</span>
          <!-- svelte-ignore a11y_autofocus -->
          <textarea autofocus={i === 0} rows={6} bind:value={values[f.name] as string} placeholder={f.placeholder}></textarea>
        </label>
      {:else}
        <label>
          <span>{f.label}</span>
          <!-- svelte-ignore a11y_autofocus -->
          <input autofocus={i === 0} type={f.type ?? "text"} bind:value={values[f.name] as string} placeholder={f.placeholder} />
        </label>
      {/if}
    {/each}
    <button type="submit" hidden aria-label="Submit"></button>
  </form>
  {#snippet footer()}
    <button onclick={() => close(null)}>Cancel</button>
    <button class={request.danger ? "danger" : "primary"} onclick={submit}>{request.confirm ?? "OK"}</button>
  {/snippet}
</Modal>
