<script lang="ts">
  import Modal from "uifussel/components/Modal.svelte";
  import PackageName from "../components/PackageName.svelte";
  import type { PlannedChange } from "../lib/actions";
  import Icon from "uifussel/components/Icon.svelte";
  import { WarnIcon } from "../lib/icons";
  import { UPDATE_LABELS } from "../lib/versions";

  /** Lists every change "update all" would make; the user can leave some out. */
  let {
    title,
    changes,
    workspace,
    onClose,
  }: { title: string; changes: PlannedChange[]; workspace: string; onClose: (changes: PlannedChange[] | null) => void } = $props();

  const key = (c: PlannedChange) => `${c.section}\u0000${c.name}`;
  // All picked when it opens; the list does not change while it is open.
  const all = () => changes.map(key);
  let picked = $state(new Set(all()));
  const chosen = $derived(changes.filter((c) => picked.has(key(c))));

  const majors = $derived(chosen.filter((c) => c.kind === "major").length);
  const setAll = (on: boolean) => (picked = new Set(on ? all() : []));

  const toggle = (c: PlannedChange) => {
    const next = new Set(picked);
    if (!next.delete(key(c))) next.add(key(c));
    picked = next;
  };
</script>

<Modal {title} wide onClose={() => onClose(null)}>
  <p class="dialog-text">These packages of <strong>{workspace}</strong> get new versions. Each range keeps its kind; only the version in it moves.</p>
  <div class="updates-list">
    <label class="updates-head">
      <input
        type="checkbox"
        checked={chosen.length === changes.length}
        indeterminate={chosen.length > 0 && chosen.length < changes.length}
        onchange={(e) => setAll(e.currentTarget.checked)}
        aria-label="All"
      />
      <span>{chosen.length} of {changes.length} picked</span>
    </label>
    <ul>
      {#each changes as c (key(c))}
        <li>
          <label class="updates-row" class:off={!picked.has(key(c))}>
            <input type="checkbox" checked={picked.has(key(c))} onchange={() => toggle(c)} aria-label={c.name} />
            <PackageName name={c.name} />
            <span class="updates-versions mono">
              <span class="updates-from">{c.from ?? "–"}</span>
              <span class="updates-arrow">→</span>
              <span class="update-{c.kind}">{c.version}</span>
            </span>
            <span class="update-badge {c.kind}">{UPDATE_LABELS[c.kind]}</span>
          </label>
        </li>
      {/each}
    </ul>
  </div>
  {#snippet footer()}
    {#if majors}
      <span class="updates-warning"><Icon of={WarnIcon} size={13} /> {majors === 1 ? "A major update" : `${majors} major updates`} may need changes to your code.</span>
    {/if}
    <button onclick={() => onClose(null)}>Cancel</button>
    <button class="primary" disabled={chosen.length === 0} onclick={() => onClose(chosen)}>
      Update {chosen.length} {chosen.length === 1 ? "package" : "packages"}
    </button>
  {/snippet}
</Modal>
