<script lang="ts" module>
  const COLORS = ["blue", "mauve", "peach", "green", "teal", "pink", "yellow", "sapphire", "lavender", "red", "flamingo", "sky"];

  /** The same colour for the same scope, so packages of one vendor look alike. */
  function colorOf(key: string): string {
    let hash = 0;
    for (const c of key) hash = (hash * 31 + c.charCodeAt(0)) | 0;
    return `var(--ctp-${COLORS[Math.abs(hash) % COLORS.length]})`;
  }

  /** `text` cut into the parts outside and inside `[from, to)`. */
  function marked(text: string, from: number, to: number): { text: string; hit: boolean }[] {
    const a = Math.max(0, Math.min(text.length, from));
    const b = Math.max(a, Math.min(text.length, to));
    return [
      { text: text.slice(0, a), hit: false },
      { text: text.slice(a, b), hit: true },
      { text: text.slice(b), hit: false },
    ].filter((p) => p.text);
  }
</script>

<script lang="ts">
  /** A package name: a coloured initial, the scope stepped back, the name itself in front; `match` lights up a filter. */
  /** `hideScope` for a package listed under its scope, which is shown once above it. */
  /** `description`, when given, goes in a second line under the name. */
  let {
    name,
    match = "",
    avatar = true,
    hideScope = false,
    description = null,
  }: { name: string; match?: string; avatar?: boolean; hideScope?: boolean; description?: string | null } = $props();

  // Maven and Gradle: `group:artifact`, the artifact in front and its group after it.
  const colon = $derived(name.startsWith("@") ? -1 : name.indexOf(":"));
  const slash = $derived(name.startsWith("@") ? name.indexOf("/") : colon);
  const scope = $derived(slash > 0 ? name.slice(0, slash + 1) : "");
  const base = $derived(slash > 0 ? name.slice(slash + 1) : name);
  // A scope alone (`@tauri-apps/`) takes the initial of the scope.
  const initial = $derived(((base || scope).match(/[a-z0-9]/i)?.[0] ?? "?").toUpperCase());

  const hit = $derived.by(() => {
    const m = match.trim().toLowerCase();
    const at = m ? name.toLowerCase().indexOf(m) : -1;
    return at < 0 ? [0, 0] : [at, at + m.length];
  });
</script>

<!-- On one line: whitespace here would show between scope and name. -->
{#snippet highlighted(text: string, from: number, to: number)}{#each marked(text, from, to) as part, i (i)}{#if part.hit}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}{/snippet}

<span class="pkg-name">
  {#if avatar && !hideScope}<span class="pkg-avatar" style:--pkg={colorOf(scope || base)} aria-hidden="true">{initial}</span>{/if}
  <span class="pkg-lines">
    <span class="pkg-text" title={name}>
      {#if colon > 0}<span class="pkg-base">{@render highlighted(base, hit[0] - scope.length, hit[1] - scope.length)}</span
        >{#if !hideScope}<span class="pkg-group">{@render highlighted(scope.slice(0, -1), hit[0], hit[1])}</span>{/if}{:else}{#if scope && !hideScope}<span
            class="pkg-scope">{@render highlighted(scope, hit[0], hit[1])}</span
          >{/if}<span class="pkg-base">{@render highlighted(base, hit[0] - scope.length, hit[1] - scope.length)}</span
        >{/if}
    </span>
    {#if description}<span class="pkg-description" title={description}>{description}</span>{/if}
  </span>
</span>
