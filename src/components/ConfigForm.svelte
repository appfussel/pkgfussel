<script lang="ts" module>
  import type { ConfigValue } from "../lib/api";

  const keyText = (key: string[]) => key.join(".");
  const textOf = (v: ConfigValue | undefined) => (v?.type === "text" ? v.value : "");
  const text = (value: string): ConfigValue => ({ type: "text", value });
  const list = (items: string[]): ConfigValue => ({ type: "list", items });

  /** `https://npm.example.com/path` → `//npm.example.com/path/`, as `.npmrc` names a login. */
  function loginHost(url: string): string {
    const rest = url.trim().replace(/^[a-z]+:/i, "").replace(/^\/*/, "");
    return rest ? `//${rest.endsWith("/") ? rest : `${rest}/`}` : "";
  }

  /** The dropdown entry for "not set"; real values, even an empty one, differ from it. */
  const UNSET = "\u0000unset";
  const BOOL = [
    { value: "true", label: "Yes" },
    { value: "false", label: "No" },
  ];

  export type SetValue = (key: string[], value: ConfigValue | null) => Promise<void>;
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { isSecret, known, registriesOf, sameKey, settingsFor, type Setting } from "../lib/configSettings";
  import type { ConfigFile, PackageManager } from "../lib/api";
  import { HideIcon, PlusIcon, RemoveIcon, ShowIcon } from "../lib/icons";
  import Dropdown from "uifussel/components/Dropdown.svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import ListEditor from "./ListEditor.svelte";

  /** The settings of one config file as a form; every change is written at once through `onSet`. */
  let {
    file,
    pm,
    busy = false,
    onSet,
    onComment,
    onText,
  }: {
    file: ConfigFile;
    pm: PackageManager | undefined;
    busy?: boolean;
    onSet: SetValue;
    onComment: (key: string[], comment: string | null) => Promise<void>;
    onText: () => void;
  } = $props();

  const entries = $derived(file.entries ?? []);
  const entryOf = (key: string[]) => entries.find((e) => sameKey(e.key, key));
  const valueOf = (key: string[]) => entryOf(key)?.value;

  const saveComment = (key: string[], raw: string) => {
    const comment = raw.trim();
    if (comment === (entryOf(key)?.comment ?? "")) return;
    onComment(key, comment || null);
  };

  const settings = $derived(settingsFor(file.name, pm));
  const groups = $derived(
    settings.reduce<{ name: string; settings: Setting[] }[]>((all, s) => {
      const group = all.find((g) => g.name === s.group);
      if (group) group.settings.push(s);
      else all.push({ name: s.group, settings: [s] });
      return all;
    }, []),
  );

  const ini = $derived(file.format === "ini");
  const registries = $derived(ini ? registriesOf(entries) : { scopes: [], logins: [] });
  const others = $derived(
    entries.filter(
      (e) =>
        !known(file.name, e.key) &&
        !registries.scopes.some((s) => s.entry === e) &&
        !registries.logins.some((l) => l.entry === e),
    ),
  );

  // Logins stay hidden until shown, one by one.
  let shown = $state<Record<string, boolean>>({});

  /** What an empty field shows: the default, then an example, so neither looks like a value. */
  const hint = (s: Setting) => {
    const example = s.kind.type === "text" || s.kind.type === "number" ? s.kind.placeholder : undefined;
    const parts = [s.fallback && `Default: ${s.fallback}`, example && example !== s.fallback && `e.g. ${example}`];
    return parts.filter(Boolean).join(", ") || "Not set";
  };
  const eg = (example: string) => `e.g. ${example}`;

  /** Writes `raw`, or removes the setting when it is empty. */
  const commit = (key: string[], raw: string) => {
    const value = raw.trim();
    if (value === textOf(valueOf(key))) return;
    onSet(key, value === "" ? null : text(value));
  };

  // New entries.
  let addKind = $state<"scope" | "login" | "other">(untrack(() => (ini ? "scope" : "other")));
  let addName = $state("");
  let addValue = $state("");

  const addKey = $derived.by((): string[] | null => {
    const name = addName.trim();
    if (!name) return null;
    if (addKind === "scope") return [`${name.startsWith("@") ? name : `@${name}`}:registry`];
    if (addKind === "login") return loginHost(name) ? [`${loginHost(name)}:_authToken`] : null;
    return file.format === "toml" || file.format === "xml" ? name.split(".").map((p) => p.trim()) : [name];
  });

  // An option without a value is a flag.
  const flags = $derived(file.format === "arguments");
  const add = async () => {
    if (!addKey || (!addValue.trim() && !flags)) return;
    await onSet(addKey, text(addValue.trim() || "true"));
    addName = "";
    addValue = "";
  };

  const ADD_KINDS = ["scope", "login", "other"] as const;
  const ADD_LABELS = { scope: "Registry for a scope", login: "Login for a registry", other: "Other setting" } as const;
</script>

{#snippet trash(key: string[], title: string)}
  <button class="icon config-remove" {title} aria-label={title} disabled={busy} onclick={() => onSet(key, null)}>
    <Icon of={RemoveIcon} size={14} />
  </button>
{/snippet}

{#snippet commentField(key: string[])}
  {@const comment = entryOf(key)?.comment ?? ""}
  {#if file.format === "json" || file.format === "xml" || file.format === "arguments"}
    <!-- Comments of these are changed as text. -->
  {:else if comment.includes("\n")}
    <textarea
      class="config-comment"
      rows={comment.split("\n").length}
      value={comment}
      disabled={busy}
      spellcheck="false"
      aria-label="Comment"
      onchange={(e) => saveComment(key, e.currentTarget.value)}
    ></textarea>
  {:else}
    <input
      class="config-comment"
      value={comment}
      disabled={busy}
      spellcheck="false"
      placeholder="Add a comment"
      aria-label="Comment"
      onchange={(e) => saveComment(key, e.currentTarget.value)}
    />
  {/if}
{/snippet}

{#snippet secretInput(key: string[], value: string)}
  {@const id = keyText(key)}
  <span class="config-secret-input">
    <input
      type={shown[id] ? "text" : "password"}
      {value}
      disabled={busy}
      spellcheck="false"
      autocomplete="off"
      placeholder="Not set"
      onchange={(e) => commit(key, e.currentTarget.value)}
    />
    <button class="icon" title={shown[id] ? "Hide" : "Show"} onclick={() => (shown = { ...shown, [id]: !shown[id] })}>
      <Icon of={shown[id] ? HideIcon : ShowIcon} size={14} />
    </button>
  </span>
{/snippet}

{#snippet control(s: Setting)}
  {@const value = valueOf(s.key)}
  {@const current = textOf(value)}
  {#if value?.type === "complex"}
    <button class="link" onclick={onText}>Nested, change as text</button>
  {:else if s.kind.type === "bool" || s.kind.type === "choice"}
    {@const choices = s.kind.type === "bool" ? BOOL : s.kind.options}
    {@const custom = value && !choices.some((o) => o.value === current) ? [current] : []}
    <Dropdown
      value={value ? current : UNSET}
      options={[UNSET, ...choices.map((o) => o.value), ...custom]}
      labelOf={(v) => (v === UNSET ? `Default${s.fallback ? ` (${s.fallback})` : ""}` : (choices.find((o) => o.value === v)?.label ?? v))}
      onChange={(v) => onSet(s.key, v === UNSET ? null : text(v))}
      disabled={busy}
      label={s.label}
    />
  {:else if s.kind.type === "list"}
    <ListEditor
      items={value?.type === "list" ? value.items : current ? [current] : []}
      placeholder={s.kind.placeholder ? `Add, ${eg(s.kind.placeholder)}` : undefined}
      disabled={busy}
      onChange={(items) => onSet(s.key, items.length ? list(items) : null)}
    />
  {:else if s.kind.type === "secret"}
    {@render secretInput(s.key, current)}
  {:else}
    <input
      class="config-text"
      value={current}
      disabled={busy}
      spellcheck="false"
      inputmode={s.kind.type === "number" ? "numeric" : undefined}
      placeholder={hint(s)}
      onchange={(e) => commit(s.key, e.currentTarget.value)}
    />
  {/if}
{/snippet}

<div class="config-form">
  {#each groups as g (g.name)}
    <h4 class="config-group">{g.name}</h4>
    {#each g.settings as s (keyText(s.key))}
      {@const set = !!valueOf(s.key)}
      <div class="settings-item config-setting" class:set>
        <div class="settings-label">
          <span>{s.label}</span>
          <span class="settings-hint">{s.about} <code class="config-key">{keyText(s.key)}</code></span>
        </div>
        <div class="settings-control config-control">
          {@render control(s)}
          {#if set}
            {@render trash(s.key, "Remove, back to the default")}
            {@render commentField(s.key)}
          {/if}
        </div>
      </div>
    {/each}
  {/each}

  {#if ini}
    <h4 class="config-group">Scopes and logins</h4>
    {#each registries.scopes as r (r.scope)}
      <div class="settings-item config-setting set">
        <div class="settings-label">
          <span class="mono">{r.scope}</span>
          <span class="settings-hint">Packages named {r.scope}/… come from this registry.</span>
        </div>
        <div class="settings-control config-control">
          <input class="config-text" value={textOf(r.entry.value)} disabled={busy} spellcheck="false" onchange={(e) => commit(r.entry.key, e.currentTarget.value)} />
          {@render trash(r.entry.key, `Remove the registry of ${r.scope}`)}
          {@render commentField(r.entry.key)}
        </div>
      </div>
    {/each}
    {#each registries.logins as l (l.entry.key[0])}
      <div class="settings-item config-setting set">
        <div class="settings-label">
          <span class="mono">{l.host}</span>
          <span class="settings-hint">{l.field === "_authToken" ? "Login token" : l.field} for this registry.</span>
        </div>
        <div class="settings-control config-control">
          {#if isSecret(l.entry.key)}
            {@render secretInput(l.entry.key, textOf(l.entry.value))}
          {:else}
            <input class="config-text" value={textOf(l.entry.value)} disabled={busy} spellcheck="false" onchange={(e) => commit(l.entry.key, e.currentTarget.value)} />
          {/if}
          {@render trash(l.entry.key, `Remove the login for ${l.host}`)}
          {@render commentField(l.entry.key)}
        </div>
      </div>
    {/each}
    {#if !registries.scopes.length && !registries.logins.length}
      <p class="settings-hint config-none">No registries for single scopes and no logins.</p>
    {/if}
  {/if}

  {#if others.length}
    <h4 class="config-group">Other settings</h4>
    {#each others as e (keyText(e.key))}
      <div class="settings-item config-setting set">
        <div class="settings-label">
          <span class="mono">{keyText(e.key)}</span>
        </div>
        <div class="settings-control config-control">
          {#if e.value.type === "complex"}
            <button class="link" onclick={onText}>Nested, change as text</button>
          {:else if e.value.type === "list"}
            <ListEditor items={e.value.items} disabled={busy} onChange={(items) => onSet(e.key, items.length ? list(items) : null)} />
          {:else if isSecret(e.key)}
            {@render secretInput(e.key, e.value.value)}
          {:else}
            <input class="config-text" value={e.value.value} disabled={busy} spellcheck="false" onchange={(ev) => commit(e.key, ev.currentTarget.value)} />
          {/if}
          {@render trash(e.key, `Remove ${keyText(e.key)}`)}
          {@render commentField(e.key)}
        </div>
      </div>
    {/each}
  {/if}

  <form class="config-add" onsubmit={(e) => (e.preventDefault(), add())}>
    {#if ini}
      <Dropdown value={addKind} options={ADD_KINDS} labelOf={(k) => ADD_LABELS[k]} onChange={(k) => (addKind = k)} label="What to add" />
    {/if}
    <input
      bind:value={addName}
      spellcheck="false"
      placeholder={addKind === "scope" ? `Scope, ${eg("@company")}` : addKind === "login" ? `Registry, ${eg("https://npm.example.com/")}` : file.format === "toml" ? `Name, ${eg("install.cache.dir")}` : file.format === "xml" ? `Name, ${eg("servers.company.username")}` : flags ? `Option, ${eg("--fail-at-end")}` : "Name"}
    />
    <input
      bind:value={addValue}
      type={addKind === "login" ? "password" : "text"}
      spellcheck="false"
      placeholder={addKind === "scope" ? `Registry, ${eg("https://npm.example.com/")}` : addKind === "login" ? "Token, or ${NPM_TOKEN}" : flags ? "Value, empty for a flag" : "Value"}
    />
    <button type="submit" class="with-icon" disabled={busy || !addKey || (!addValue.trim() && !flags)}><Icon of={PlusIcon} size={14} /> Add</button>
  </form>
</div>
