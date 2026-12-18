<script lang="ts">
  import { KeyboardIcon, UndoIcon, WarnIcon } from "../lib/icons";
  import { comboOf, keysOf, SHORTCUTS, shortcuts, usable, type ShortcutId } from "../lib/shortcuts.svelte";
  import Icon from "uifussel/components/Icon.svelte";

  /** The shortcut list of Settings: click a shortcut, then press the new combination. */
  let editing = $state<ShortcutId | null>(null);
  let hint = $state("");

  const groups = [...new Set(SHORTCUTS.map((s) => s.group))];
  const label = (id: ShortcutId) => SHORTCUTS.find((s) => s.id === id)!.label;

  const start = (id: ShortcutId) => {
    editing = id;
    hint = "";
    shortcuts.recording = true;
  };

  const stop = () => {
    editing = null;
    hint = "";
    shortcuts.recording = false;
  };

  $effect(() => stop);

  const onKey = (e: KeyboardEvent) => {
    if (!editing) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) return stop();
    if ((e.key === "Backspace" || e.key === "Delete") && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      shortcuts.set(editing, "");
      return stop();
    }
    const combo = comboOf(e);
    if (!combo) return;
    if (!usable(combo)) {
      hint = "Use Ctrl or Alt, or a function key";
      return;
    }
    shortcuts.set(editing, combo);
    stop();
  };
</script>

<svelte:window onkeydowncapture={onKey} onmousedown={(e) => editing && !(e.target as Element).closest(".shortcut-key.recording") && stop()} />

<div class="shortcut-groups">
  {#each groups as group (group)}
    <div class="shortcut-group">
      <h3>{group}</h3>
      <ul class="shortcut-list">
        {#each SHORTCUTS.filter((s) => s.group === group) as s (s.id)}
          {@const combo = shortcuts.get(s.id)}
          {@const clashes = shortcuts.clashes(s.id, combo)}
          <li>
            <span class="shortcut-label">
              {s.label}
              {#if clashes.length}
                <span class="shortcut-clash" title="Only the first one in this list runs">
                  <Icon of={WarnIcon} size={12} /> also {clashes.map(label).join(", ")}
                </span>
              {/if}
            </span>
            {#if shortcuts.changed(s.id)}
              <button class="icon" title="Back to {s.combo}" onclick={() => shortcuts.reset(s.id)}><Icon of={UndoIcon} /></button>
            {/if}
            <button class="shortcut-key{editing === s.id ? ' recording' : ''}" title="Change" onclick={() => (editing === s.id ? stop() : start(s.id))}>
              {#if editing === s.id}
                <span class="shortcut-prompt">{hint || "Press keys… (Backspace turns it off)"}</span>
              {:else if combo}
                {#each keysOf(combo) as k, i (i)}<kbd>{k}</kbd>{/each}
              {:else}
                <span class="shortcut-prompt">Off</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    </div>
  {/each}
  <p class="settings-hint shortcut-fixed">
    <Icon of={KeyboardIcon} size={13} />
    Also: <kbd>Shift</kbd> twice finds an action, <kbd>Ctrl</kbd><kbd>1</kbd>…<kbd>9</kbd> picks a tab, the arrows move
    through lists, <kbd>Menu</kbd> or <kbd>Shift</kbd><kbd>F10</kbd> opens a package's actions.
  </p>
</div>
