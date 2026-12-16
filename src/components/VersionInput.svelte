<script lang="ts">
  /**
   * A version as three number fields that look like one: `.` or → at the end moves on, ← at the
   * start or Backspace in an empty part moves back, ↑/↓ count, pasting `1.2.3` fills all three.
   */
  let {
    parts = $bindable(),
    disabled = false,
    label = "Version",
  }: { parts: [string, string, string]; disabled?: boolean; label?: string } = $props();

  const NAMES = ["Major", "Minor", "Patch"];
  const inputs: HTMLInputElement[] = [];

  const focus = (i: number, at: "start" | "end") => {
    const input = inputs[i];
    if (!input) return;
    input.focus();
    const pos = at === "start" ? 0 : input.value.length;
    input.setSelectionRange(pos, pos);
  };

  const set = (i: number, value: string) => {
    const next: [string, string, string] = [...parts];
    next[i] = value;
    parts = next;
  };

  function input(i: number, e: Event & { currentTarget: HTMLInputElement }) {
    const raw = e.currentTarget.value;
    // A dot typed or pasted in the middle splits the version over the parts that follow.
    const pieces = raw.split(".").map((s) => s.replace(/\D/g, ""));
    const next: [string, string, string] = [...parts];
    pieces.slice(0, 3 - i).forEach((piece, k) => (next[i + k] = piece));
    parts = next;
    e.currentTarget.value = next[i];
    if (pieces.length > 1) focus(Math.min(2, i + pieces.length - 1), "end");
  }

  function keydown(i: number, e: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    const el = e.currentTarget;
    const atStart = el.selectionStart === 0 && el.selectionEnd === 0;
    const atEnd = el.selectionStart === el.value.length;
    if ((e.key === "." || e.key === ",") && i < 2) {
      e.preventDefault();
      focus(i + 1, "start");
      inputs[i + 1]?.select();
    } else if (e.key === "ArrowRight" && atEnd && i < 2) {
      e.preventDefault();
      focus(i + 1, "start");
    } else if (e.key === "ArrowLeft" && atStart && i > 0) {
      e.preventDefault();
      focus(i - 1, "end");
    } else if (e.key === "Backspace" && atStart && i > 0) {
      e.preventDefault();
      focus(i - 1, "end");
    } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      const n = Number(parts[i] || "0") + (e.key === "ArrowUp" ? 1 : -1);
      set(i, String(Math.max(0, n)));
    }
  }

  function paste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData("text").trim().replace(/^[v=^~<>\s]+/, "") ?? "";
    const m = /^(\d+)(?:\.(\d+))?(?:\.(\d+))?/.exec(text);
    if (!m || !text.includes(".")) return;
    e.preventDefault();
    parts = [m[1], m[2] ?? "0", m[3] ?? "0"];
    focus(2, "end");
  }
</script>

<div class="version-input" class:disabled role="group" aria-label={label}>
  {#each parts as part, i (i)}
    {#if i > 0}<span class="version-dot" aria-hidden="true">.</span>{/if}
    <input
      bind:this={inputs[i]}
      value={part}
      {disabled}
      inputmode="numeric"
      autocomplete="off"
      spellcheck="false"
      placeholder="0"
      aria-label={NAMES[i]}
      style:width="{Math.max(1, part.length)}ch"
      oninput={(e) => input(i, e)}
      onkeydown={(e) => keydown(i, e)}
      onpaste={paste}
      onfocus={(e) => e.currentTarget.select()}
    />
  {/each}
</div>
