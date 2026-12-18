<script lang="ts" module>
  import type { EcosystemKind, PackageManager, Section } from "../lib/api";
  import { isJvm } from "../lib/projects";

  /** What the dialog asks for: a package, the section it goes in, its range and, in a multiplatform
   * project, its platforms. */
  export type Addition = { name: string; section: Section; range: string; platforms: string[] };

  const SECTIONS: Record<EcosystemKind, readonly Section[]> = {
    node: ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"],
    rust: ["dependencies", "devDependencies", "buildDependencies", "optionalDependencies"],
    php: ["dependencies", "devDependencies"],
    java: ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"],
    kotlin: ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"],
  };
  const GRADLE_SECTIONS: readonly Section[] = ["dependencies", "devDependencies", "peerDependencies"];
  const SECTION_LABELS: Record<Section, string> = {
    dependencies: "Runtime",
    devDependencies: "Development",
    buildDependencies: "Build",
    optionalDependencies: "Optional",
    peerDependencies: "Peer",
    overrides: "Overrides",
  };

  /** 1234567 as 1.2M. */
  const count = (n: number) =>
    n >= 1e9 ? `${(n / 1e9).toFixed(1)}B` : n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(n);
</script>

<script lang="ts">
  import Dropdown from "uifussel/components/Dropdown.svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import Modal from "uifussel/components/Modal.svelte";
  import PackageName from "../components/PackageName.svelte";
  import { api, errorMessage, type Package, type PackageDetails, type Platform, type SearchHit } from "../lib/api";
  import { SearchIcon, WarnIcon } from "../lib/icons";
  import { ancestors, platformLabel } from "../lib/platforms";
  import { explainRange } from "../lib/ranges";
  import { KINDS, LABELS, writeRange, type RangeKind } from "./RangeDialog.svelte";

  /** Finds a package in the registry and picks its version, range and section. */
  let {
    ecosystem,
    manager,
    hierarchy = [],
    root,
    workspace,
    declared,
    onClose,
  }: {
    ecosystem: EcosystemKind;
    manager?: PackageManager;
    /** The platforms of a multiplatform workspace, parents first; the package goes in some of them. */
    hierarchy?: Platform[];
    root: string;
    /** The workspace's name, for the text. */
    workspace: string;
    /** What the workspace already has. */
    declared: Package[];
    onClose: (addition: Addition | null) => void;
  } = $props();

  let query = $state("");
  let searchInput = $state<HTMLInputElement>();
  let hits = $state<SearchHit[]>([]);
  let searching = $state(false);
  let searchError = $state<string | null>(null);
  let active = $state(0);

  let picked = $state<SearchHit | null>(null);
  let details = $state<PackageDetails | null>(null);
  let detailsError = $state<string | null>(null);
  let version = $state("");
  let kind = $state<RangeKind>("minor");
  let section = $state<Section>("dependencies");
  const platforms = $derived(hierarchy.map((p) => p.name));
  // svelte-ignore state_referenced_locally
  let chosen = $state<string[]>(hierarchy.length ? ["common"] : []);
  /** A platform covers those below it: picking one drops those above and below it. */
  const togglePlatform = (pl: string) => {
    if (chosen.includes(pl)) {
      if (chosen.length > 1) chosen = chosen.filter((c) => c !== pl);
      return;
    }
    const related = (c: string) => ancestors(hierarchy, c).has(pl) || ancestors(hierarchy, pl).has(c);
    chosen = platforms.filter((p) => p === pl || (chosen.includes(p) && !related(p)));
  };
  /** The source set a platform's dependencies go in. */
  const sourceSet = (pl: string) => (section !== "devDependencies" ? `${pl}Main` : pl === "android" ? "androidUnitTest" : `${pl}Test`);

  // Searches once typing pauses; an answer to an older query is dropped.
  let asked = 0;
  $effect(() => {
    const text = query.trim();
    const ask = ++asked;
    if (!text) {
      hits = [];
      searching = false;
      searchError = null;
      return;
    }
    searching = true;
    const timer = setTimeout(async () => {
      try {
        const found = await api.searchPackages(ecosystem, root, text);
        if (ask !== asked) return;
        hits = found;
        searchError = null;
        active = 0;
      } catch (e) {
        if (ask === asked) searchError = errorMessage(e);
      } finally {
        if (ask === asked) searching = false;
      }
    }, 250);
    return () => clearTimeout(timer);
  });

  const pick = async (hit: SearchHit) => {
    picked = hit;
    details = null;
    detailsError = null;
    version = hit.version ?? "";
    try {
      const found = await api.packageDetails(ecosystem, root, hit.name, false);
      if (picked !== hit) return;
      details = found;
      version = found.latest ?? hit.version ?? found.versions[0]?.version ?? "";
    } catch (e) {
      if (picked === hit) detailsError = errorMessage(e);
    }
  };

  /** Releases newest first, then the pre-releases; deprecated and yanked ones are left out. */
  const versions = $derived.by(() => {
    const all = (details?.versions ?? []).filter((v) => !v.deprecated).map((v) => v.version);
    const listed = [...all.filter((v) => !v.includes("-")), ...all.filter((v) => v.includes("-"))].slice(0, 60);
    return version && !listed.includes(version) ? [version, ...listed] : listed;
  });

  const kinds = KINDS.filter((k) => k !== "any");
  const label = (s: Section) =>
    s === "peerDependencies" && manager === "gradle" ? "Compile only" : s === "peerDependencies" && isJvm(ecosystem) ? "Provided" : SECTION_LABELS[s];
  const range = $derived(version ? writeRange(ecosystem, kind, version.replace(/^v(?=\d)/, "")) : null);
  const explained = $derived(range ? explainRange(range, { type: "registry", name: picked?.name ?? "", range }, ecosystem) : null);
  const already = $derived(picked ? declared.filter((p) => p.name === picked!.name) : []);

  const submit = () => picked && range && onClose({ name: picked.name, section, range, platforms: platforms.length > 1 ? chosen : [] });

  const onSearchKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" && hits.length) {
      e.preventDefault();
      active = Math.min(hits.length - 1, active + 1);
    } else if (e.key === "ArrowUp" && hits.length) {
      e.preventDefault();
      active = Math.max(0, active - 1);
    } else if (e.key === "Enter" && hits[active]) {
      e.preventDefault();
      pick(hits[active]);
    }
  };
</script>

<Modal title="Add package" wide onClose={() => onClose(null)}>
  <div class="form add-package">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="add-search" onclick={() => searchInput?.focus()}>
      <Icon of={SearchIcon} size={15} />
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:this={searchInput}
        autofocus
        placeholder={ecosystem === "rust" ? "Search crates.io" : ecosystem === "php" ? "Search Packagist" : isJvm(ecosystem) ? "Search Maven Central" : "Search the registry"}
        aria-label="Search"
        spellcheck="false"
        autocomplete="off"
        bind:value={query}
        onkeydown={onSearchKey}
      />
      <span class="add-search-state" aria-hidden={!searching}>{#if searching}<span class="spinner small"></span>{/if}</span>
    </div>

    <div class="add-results" role="listbox" aria-label="Found packages">
      {#if searchError}
        <p class="add-empty danger-text"><Icon of={WarnIcon} size={13} /> {searchError}</p>
      {:else if !query.trim()}
        <p class="add-empty">Type a name or what the package should do.</p>
      {:else if !searching && hits.length === 0}
        <p class="add-empty">Nothing found for “{query.trim()}”.</p>
      {/if}
      {#each hits as hit, i (hit.name)}
        <button
          type="button"
          role="option"
          aria-selected={picked?.name === hit.name}
          class="add-hit"
          class:active={i === active}
          class:picked={picked?.name === hit.name}
          onclick={() => ((active = i), pick(hit))}
        >
          <span class="add-hit-head">
            <PackageName name={hit.name} match={query.trim()} />
            {#if hit.version}<span class="mono muted">{hit.version}</span>{/if}
            <span class="spacer"></span>
            {#if hit.downloads}<span class="muted small-text" title="Downloads lately">{count(hit.downloads)} ↓</span>{/if}
          </span>
          {#if hit.description && hit.description !== hit.name}<span class="add-hit-description">{hit.description}</span>{/if}
        </button>
      {/each}
    </div>

    {#if picked}
      <div class="add-choice">
        <div class="field">
          <span>Version</span>
          {#if detailsError}
            <span class="danger-text small-text" title={detailsError}><Icon of={WarnIcon} size={13} /> Versions unknown, using {version || "none"}</span>
          {:else}
            <Dropdown value={version} options={versions} onChange={(v) => (version = v)} label="Version" disabled={!details} />
          {/if}
        </div>
        <div class="field">
          <span>Updates</span>
          <Dropdown value={kind} options={kinds} labelOf={(k) => LABELS[k]} onChange={(k) => (kind = k)} label="Updates" />
        </div>
        <div class="field">
          <span>Section</span>
          <Dropdown value={section} options={manager === "gradle" ? GRADLE_SECTIONS : SECTIONS[ecosystem]} labelOf={label} onChange={(s) => (section = s)} label="Section" />
        </div>
      </div>
      {#if platforms.length > 1}
        <div class="add-platforms">
          <span>Platforms</span>
          <div class="segmented" role="group" aria-label="Platforms">
            {#each platforms as pl (pl)}
              <button class:active={chosen.includes(pl)} aria-pressed={chosen.includes(pl)} onclick={() => togglePlatform(pl)}>{platformLabel(pl)}</button>
            {/each}
          </div>
          <span class="dialog-hint">
            {chosen.includes("common")
              ? `Shared goes in ${sourceSet("common")}, for every platform.`
              : `Only for ${chosen.map(platformLabel).join(" and ")}, in ${chosen.map(sourceSet).join(" and ")}.`}
          </span>
        </div>
      {/if}
      <div class="range-preview" class:empty={!explained}>
        {#if range && explained}
          <code>{picked.name} {range}</code>
          <span><strong>{explained.short}</strong>: {explained.long}</span>
        {:else}
          <span>Pick a version.</span>
        {/if}
      </div>
      {#if already.length}
        <p class="dialog-hint add-warning">
          <Icon of={WarnIcon} size={12} />
          {workspace} has it already in {already.map((p) => `${label(p.section)} as ${p.declared}`).join(", ")}{already.some((p) => p.section === section)
            ? "; adding sets the new range"
            : ""}.
        </p>
      {/if}
      <p class="dialog-hint">The package manager installs it into {workspace}.</p>
    {/if}
  </div>
  {#snippet footer()}
    <button onclick={() => onClose(null)}>Cancel</button>
    <button class="primary" disabled={!picked || !range} onclick={submit}>Add {picked?.name ?? "package"}</button>
  {/snippet}
</Modal>
