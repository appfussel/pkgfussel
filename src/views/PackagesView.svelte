<script lang="ts">
  import EmptyState from "uifussel/components/EmptyState.svelte";
  import { selectedInView } from "../lib/inView";
  import Icon from "uifussel/components/Icon.svelte";
  import PackageName from "../components/PackageName.svelte";
  import { coveredBy, platformColor, platformLabel, platformsOf } from "../lib/platforms";
  import Split from "uifussel/components/Split.svelte";
  import { addPackage, changeRange, changeable, installAll, plannedUpdates, removePackages, setVersion, updateAll } from "../lib/actions";
  import type { Package, Section } from "../lib/api";
  import { isJvm } from "../lib/projects";
  import { contextMenu } from "uifussel/lib/contextMenu.svelte";
  import {
    CheckIcon,
    ChevronDown,
    ChevronRight,
    CopyIcon,
    DevIcon,
    EditIcon,
    OptionalIcon,
    OverrideIcon,
    BuildIcon,
    PackageIcon,
    PeerIcon,
    PlusIcon,
    DownloadIcon,
    RemoveIcon,
    SearchIcon,
    UpdateIcon,
    WarnIcon,
    type IconType,
  } from "../lib/icons";
  import { usePalette } from "../lib/palette.svelte";
  import { packageKey, useProject } from "../lib/project.svelte";
  import { explainRange, rangeTag } from "../lib/ranges";
  import { shortcuts, useShortcut } from "../lib/shortcuts.svelte";
  import { stored } from "uifussel/lib/stored.svelte";
  import { UPDATE_LABELS, registryName } from "../lib/versions";
  import { SEVERITY_LABELS } from "../lib/graph";
  import DetailsPane from "./DetailsPane.svelte";

  /** The dependencies of the picked workspace, grouped by section; a click shows the details on the right. */
  const project = useProject();
  let filter = $state("");
  let input = $state<HTMLInputElement>();
  const onlyUpdates = stored("packages.onlyUpdates", false);

  useShortcut("filter", () => input?.focus());

  usePalette(() => {
    const running = project.running && "A command runs";
    const scopes = [
      ["Apply patch updates", "patch"],
      ["Apply minor and patch updates", "minor"],
      ["Apply all updates, major included", "major"],
    ] as const;
    const all = scopes.map(([label, scope]) => {
      const n = plannedUpdates(project, scope).length;
      return { label: `${label} (${n})`, group: "Update", icon: UpdateIcon, disabled: running || (n === 0 && "None"), run: () => updateAll(project, scope) };
    });
    const single = project.packages.flatMap((p) => {
      const s = project.status(p);
      if (!s?.latest || s.update === "none" || !changeable(p)) return [];
      const latest = s.latest;
      return [{ label: `Update ${p.name} to ${latest}`, group: "Update", icon: UpdateIcon, disabled: running, run: () => setVersion(project, p, latest) }];
    });
    const ranges = project.packages.filter(changeable).map((p) => ({
      label: `Change range of ${p.name}`,
      group: "Package",
      icon: EditIcon,
      disabled: running,
      run: () => changeRange(project, p),
    }));
    const remove = project.packages.map((p) => ({
      label: `Remove ${p.name}`,
      group: "Package",
      icon: RemoveIcon,
      disabled: running,
      run: () => removePackages(project, [p]),
    }));
    return [...all, ...single, ...ranges, ...remove];
  });

  const SECTIONS = $derived<{ id: Section; label: string; hint: string; icon: IconType }[]>([
    { id: "dependencies", label: "Runtime", hint: "needed at runtime", icon: PackageIcon },
    {
      id: "devDependencies",
      label: isJvm(project.ecosystem) ? "Test" : "Development",
      hint: { node: "for building and tests only", rust: "for tests, examples and benchmarks", php: "for development and tests only", java: "for tests only", kotlin: "for tests only" }[project.ecosystem],
      icon: DevIcon,
    },
    {
      id: "buildDependencies",
      label: "Build",
      hint: project.manager === "gradle" ? "plugins, annotation processors and the build script's classpath" : "for build scripts",
      icon: BuildIcon,
    },
    project.manager === "gradle"
      ? { id: "peerDependencies", label: "Compile only", hint: "for compiling; the runtime brings these", icon: PeerIcon }
      : isJvm(project.ecosystem)
      ? { id: "peerDependencies", label: "Provided", hint: "the runtime or container brings these", icon: PeerIcon }
      : { id: "peerDependencies", label: "Peer", hint: "the project using it brings these", icon: PeerIcon },
    {
      id: "optionalDependencies",
      label: "Optional",
      hint:
        project.ecosystem === "rust"
          ? "only with the feature that turns them on"
          : isJvm(project.ecosystem)
            ? "not passed on to projects using this one"
            : "installed where they work",
      icon: OptionalIcon,
    },
    {
      id: "overrides",
      label: "Overrides",
      hint: project.ecosystem === "rust" ? "[patch] in place of the published crates" : "versions forced on every package that needs them",
      icon: OverrideIcon,
    },
  ]);

  /** Sections folded away; kept across starts. */
  const collapsed = stored<Section[]>("packages.collapsed", []);
  const toggle = (id: Section) =>
    (collapsed.value = collapsed.value.includes(id) ? collapsed.value.filter((c) => c !== id) : [...collapsed.value, id]);
  const isOpen = (id: Section) => !collapsed.value.includes(id);

  /** Packages of one scope (`@tauri-apps/…`) fold into a row of their own, once there are two of them. */
  type Row = { kind: "scope"; key: string; scope: string; packages: Package[] } | { kind: "package"; key: string; p: Package; nested: boolean };
  const collapsedScopes = stored<string[]>("packages.collapsedScopes", []);
  const scopeKey = (section: Section, scope: string) => `${section} ${scope}`;
  /** While filtering every match stays in view. */
  const scopeOpen = (section: Section, scope: string) => filter.trim() !== "" || !collapsedScopes.value.includes(scopeKey(section, scope));
  const toggleScope = (section: Section, scope: string) => {
    const key = scopeKey(section, scope);
    collapsedScopes.value = collapsedScopes.value.includes(key) ? collapsedScopes.value.filter((k) => k !== key) : [...collapsedScopes.value, key];
  };
  const scopeOf = (name: string) => (name.startsWith("@") && name.includes("/") ? name.slice(0, name.indexOf("/")) : null);

  function rowsOf(section: Section, packages: Package[]): Row[] {
    const counts = new Map<string, number>();
    for (const p of packages) {
      const scope = scopeOf(p.name);
      if (scope) counts.set(scope, (counts.get(scope) ?? 0) + 1);
    }
    const rows: Row[] = [];
    const done = new Set<string>();
    for (const p of packages) {
      const scope = scopeOf(p.name);
      if (!scope || (counts.get(scope) ?? 0) < 2) {
        rows.push({ kind: "package", key: `p:${p.name}`, p, nested: false });
        continue;
      }
      if (done.has(scope)) continue;
      done.add(scope);
      const members = packages.filter((m) => scopeOf(m.name) === scope);
      rows.push({ kind: "scope", key: `s:${scope}`, scope, packages: members });
      if (scopeOpen(section, scope)) rows.push(...members.map((m) => ({ kind: "package" as const, key: `p:${m.name}`, p: m, nested: true })));
    }
    return rows;
  }

  /** Section rows stick right under the column heads, however tall the font makes them. */
  let headHeight = $state(28);

  /** Maven and Gradle: a plain version, written, from a catalog or a BOM, is the one used; `1.0!!` too. */
  const FIXED_VERSION = /^\d[\w.-]*(!!)?$/;

  const hasUpdate = (p: Package) => (project.status(p)?.update ?? "none") !== "none";

  /** Kotlin Multiplatform: the platforms the packages are declared for. */
  const platforms = $derived(platformsOf(project.packages));
  let platform = $state("all");
  /** Declared from a registry but not on disk. */
  const missing = $derived(project.packages.filter((p) => !p.installed && p.source.type !== "workspace" && p.declared).length);
  const columns = $derived(platforms.length > 1 ? 7 : 6);

  const shown = $derived(
    project.packages.filter((p) => {
      if (!p.name.toLowerCase().includes(filter.trim().toLowerCase())) return false;
      if (platform !== "all" && platforms.includes(platform) && !p.platforms.includes(platform)) return false;
      return !onlyUpdates.value || (project.status(p)?.update ?? "none") !== "none";
    }),
  );
  const groups = $derived(SECTIONS.map((s) => ({ ...s, packages: shown.filter((p) => p.section === s.id) })).filter((g) => g.packages.length));
  const selected = $derived(project.packages.find((p) => packageKey(p) === project.selected) ?? null);

  /** A note next to the name; where a package comes from is the range column's tag. Gradle looks a
   * plugin up by its marker, which is no alias. */
  const origin = (p: Package): string | null =>
    p.source.type === "registry" && p.source.name !== p.name && !isJvm(project.ecosystem) ? `alias of ${p.source.name}` : null;

  /** The second line of an override: where it applies instead of what the package is. */
  const scope = (p: Package): string | null => {
    if (p.source.type !== "override") return p.description;
    const target = p.source.target;
    if (target.startsWith("[")) return target;
    const at = Math.max(target.lastIndexOf(">"), target.lastIndexOf("/", target.length - p.name.length - 1));
    const parents = target.slice(0, Math.max(at, 0)).replace(/^\*\*\/?/, "").replaceAll(">", " › ");
    return parents && !target.startsWith(p.name) ? `only under ${parents}` : "everywhere";
  };

  const select = (p: Package) => (project.selected = project.selected === packageKey(p) ? null : packageKey(p));

  const step = (by: number) => {
    const list = groups
      .filter((g) => isOpen(g.id))
      .flatMap((g) => rowsOf(g.id, g.packages))
      .flatMap((r) => (r.kind === "package" ? [r.p] : []));
    const at = list.findIndex((p) => packageKey(p) === project.selected);
    const next = list[Math.min(list.length - 1, Math.max(0, Number.isFinite(by) ? at + by : by > 0 ? list.length - 1 : 0))];
    if (next) project.selected = packageKey(next);
    selectedInView(grid);
  };

  let grid = $state<HTMLDivElement>();

  /** The menu of the selected row, at the row, for the menu key and Shift+F10. */
  const menuFromKeyboard = () => {
    const p = selected;
    const row = grid?.querySelector("tr.selected");
    if (!p || !row) return;
    const r = row.getBoundingClientRect();
    menu(new MouseEvent("contextmenu", { clientX: r.left + 24, clientY: r.bottom }), p);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") step(e.key === "ArrowDown" ? 1 : -1);
    else if (e.key === "Home" || e.key === "End") step(e.key === "Home" ? -Infinity : Infinity);
    else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) menuFromKeyboard();
    else if (e.key === "Delete" && selected && !project.running) removePackages(project, [selected]);
    else if (e.key === "Escape" && project.selected) project.selected = null;
    else return;
    e.preventDefault();
  };

  /** "Update all" per scope; each takes the smaller ones along. */
  const UPDATE_BUTTONS = [
    { scope: "patch", label: "Patch", title: "Apply all patch updates" },
    { scope: "minor", label: "Minor", title: "Apply all minor and patch updates" },
    { scope: "major", label: "Major", title: "Apply all updates, major ones included" },
  ] as const;

  const manifest = $derived(project.manager === "gradle" ? "build script" : { node: "package.json", rust: "Cargo.toml", php: "composer.json", java: "pom.xml", kotlin: "pom.xml" }[project.ecosystem]);

  /** Bar lengths on a root scale, so a dependency with few packages still shows. */
  const mostPulled = $derived(Math.max(1, ...[...project.pullsIn.values()].map((x) => x.total)));
  const barWidth = (n: number) => Math.max(6, Math.round((Math.sqrt(n) / Math.sqrt(mostPulled)) * 100));

  const menu = (e: MouseEvent, p: Package) => {
    const status = project.status(p);
    const cannot = !changeable(p) ? "Not from the registry" : project.running ? "A command runs" : false;
    const offer = (label: string, version: string | null | undefined, newer: boolean) =>
      version && newer && version !== p.installed
        ? [{ label: `${label} ${version}`, icon: UpdateIcon, disabled: cannot, run: () => setVersion(project, p, version) }]
        : [];
    contextMenu.open(e, [
      ...offer("Update to", status?.wanted, status?.wantedUpdate !== "none" && status?.wanted !== status?.latest),
      ...offer("Update to Latest", status?.latest, status?.update !== "none"),
      ...offer("Install", !p.installed ? (status?.wanted ?? null) : null, true),
      { label: "Change Range…", icon: EditIcon, disabled: cannot, run: () => changeRange(project, p) },
      { label: "Remove", icon: RemoveIcon, danger: true, disabled: project.running && "A command runs", run: () => removePackages(project, [p]) },
      "separator",
      { label: "Copy Name", icon: CopyIcon, run: () => navigator.clipboard.writeText(p.name) },
      { label: "Copy Declared Range", icon: CopyIcon, run: () => navigator.clipboard.writeText(p.declared) },
      { label: "Copy Installed Version", icon: CopyIcon, disabled: !p.installed && "Not installed", run: () => p.installed && navigator.clipboard.writeText(p.installed) },
      { label: "Copy Latest Version", icon: CopyIcon, disabled: !status?.latest && "Unknown", run: () => status?.latest && navigator.clipboard.writeText(status.latest) },
    ]);
  };
</script>

{#snippet packageRow(p: Package, nested: boolean)}
  {@const note = origin(p)}
  {@const s = project.status(p)}
  {@const range = explainRange(p.declared, p.source, project.ecosystem)}
  {@const tag = rangeTag(range)}
  <!-- The newest the range allows, unless it is just the version written there. -->
  {@const inRange = s?.wanted && s.wanted !== p.installed && s.wanted !== p.declared && (s.wantedUpdate !== "none" || !p.installed) ? s.wanted : null}
  {@const beyond = s?.latest && s.update !== "none" && s.latest !== inRange ? s.latest : null}
  <!-- Only the newest the range allows; a newer one outside it gets a warning next to it. An exact
       version allows no other, so there the newest is the update. -->
  {@const exact = tag.kind === "exact" || (isJvm(project.ecosystem) && FIXED_VERSION.test(p.declared))}
  {@const outside = !exact && beyond && s?.latest !== s?.wanted ? beyond : null}
  {@const update = inRange ?? (beyond && !outside ? beyond : null)}
  {@const pulls = project.pullsIn.get(packageKey(p))}
  {@const risk = project.exposure.get(packageKey(p))}
  <tr
    class:nested
    class:selected={packageKey(p) === project.selected}
    class:current={(!!s && !s.error && !inRange && !beyond) || registryName(p) === null}
    onclick={() => select(p)}
    oncontextmenu={(e) => menu(e, p)}
  >
    <td>
      <span class="package-name">
        <PackageName name={p.name} match={filter} hideScope={nested} description={scope(p)} />
        {#if note}<span class="package-origin">{note}</span>{/if}
        {#if s?.deprecated}<span class="package-deprecated" title="Deprecated: {s.deprecated}"><Icon of={WarnIcon} size={13} /></span>{/if}
      </span>
    </td>
    {#if platforms.length > 1}
      <td>
        <span class="package-platforms">
          {#each p.platforms as pl (pl)}
            {@const cover = coveredBy(project.hierarchy, p.platforms, pl)}
            <span
              class="package-platform"
              class:redundant={!!cover}
              style:--platform={platformColor(pl)}
              title={cover ? `Also declared for ${platformLabel(pl)}, which ${platformLabel(cover)} covers already` : undefined}>{platformLabel(pl)}</span>
          {/each}
        </span>
      </td>
    {/if}
    <td>
      <span class="package-range" title="{p.declared}: {range.short}, {range.long}">
        <span class="range-tag {tag.kind}">{tag.label}</span>
        {#if p.source.type !== "workspace"}
          <span class="package-declared ellipsis" class:muted={p.source.type !== "registry"}>{p.declared}</span>
        {/if}
      </span>
    </td>
    <td class="package-version">
      {#if p.installed}{p.installed}{:else}<span class="package-missing">not installed</span>{/if}
    </td>
    <td>
      {#if pulls}
        {@const shared = pulls.total - pulls.only}
        <span
          class="pulls"
          title={pulls.total
            ? `Brings in ${pulls.total} ${pulls.total === 1 ? "package" : "packages"}: ${pulls.only} only it needs, ${shared} other dependencies need as well`
            : "Needs no other packages"}
        >
          {#if pulls.total}
            <span class="pulls-count">{pulls.total}</span>
            <span class="pulls-bar" style:--pulls-width="{barWidth(pulls.total)}%">
              <span class="pulls-own" style:flex-grow={pulls.only}></span>
              <span class="pulls-shared" style:flex-grow={shared}></span>
            </span>
          {:else}
            <span class="pulls-none">–</span>
          {/if}
        </span>
      {/if}
    </td>
    <td>
      {#if risk}
        {@const first = risk.culprits[0]}
        <button
          class="package-risk severity-{risk.severity}"
          title={[
            `${risk.count} known ${risk.count === 1 ? "vulnerability" : "vulnerabilities"} in:`,
            ...risk.culprits.map((c) => `${c.name}${c.self ? " itself" : ""} ${c.version} (${c.severity})`),
            "Click to open the audit",
          ].join("\n")}
          onclick={(e) => (e.stopPropagation(), (project.auditFilter = p.name), project.show("audit"))}
        >
          <span class="severity-badge">{SEVERITY_LABELS[risk.severity]}</span>
          <span class="package-risk-culprit ellipsis">
            {first.self ? "itself" : first.name}{#if risk.culprits.length > 1}<span class="package-risk-more"> +{risk.culprits.length - 1}</span>{/if}
          </span>
        </button>
      {/if}
    </td>
    <td class="package-version">
      {#if registryName(p) === null}
        <span class="package-missing" title="Not from the registry, so there is nothing to compare">–</span>
      {:else if s?.error}
        <span class="package-missing" title={s.error}>registry unavailable</span>
      {:else if !s}
        {#if project.checking}<span class="package-missing">…</span>{/if}
      {:else if !inRange && !beyond}
        <span class="package-current"><Icon of={CheckIcon} size={13} /> up to date</span>
      {:else}
        {@const kind = inRange ? s.wantedUpdate : s.update}
        <span class="package-updates">
          {#if update}
            <span class="package-update" title={exact && !inRange ? `Latest; the exact version ${p.declared} changes to it` : `The newest version ${p.declared} allows`}>
              <span class="update-{kind}">{update}</span>
              {#if kind !== "none"}<span class="update-badge {kind}">{UPDATE_LABELS[kind]}</span>{/if}
            </span>
          {:else}
            <span class="package-current" title="Nothing newer within {p.declared}"><Icon of={CheckIcon} size={13} /> up to date</span>
          {/if}
          {#if outside}
            <span class="package-outside" title="Newer: {outside} ({UPDATE_LABELS[s.update].toLowerCase()}), but outside {p.declared}; updating to it changes the range">
              <Icon of={WarnIcon} size={15} />
            </span>
          {/if}
        </span>
      {/if}
    </td>
  </tr>
{/snippet}

{#snippet list()}
  <section class="packages">
    <div class="bar packages-bar">
      <label class="search-box packages-filter">
        <Icon of={SearchIcon} />
        <input bind:this={input} placeholder="Filter packages" bind:value={filter} onkeydown={(e) => e.key === "Escape" && (filter = "")} />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={onlyUpdates.value} />
        Only updates
      </label>
      {#if platforms.length > 1}
        <div class="segmented" role="group" aria-label="Declared for">
          <button class:active={platform === "all" || !platforms.includes(platform)} onclick={() => (platform = "all")}>All</button>
          {#each platforms as pl (pl)}
            <button class:active={platform === pl} onclick={() => (platform = pl)}>{platformLabel(pl)}</button>
          {/each}
        </div>
      {/if}
      <span class="spacer"></span>
      {#if project.checking}
        <span class="muted small-text packages-checking"><span class="spinner small"></span> Asking the registry…</span>
      {:else if project.checkError}
        <span class="packages-note danger-text" title={project.checkError}><Icon of={WarnIcon} size={14} /> Registry check failed</span>
      {:else if project.stale}
        <span class="packages-note" title="The registry could not be reached; refresh to try again">
          <Icon of={WarnIcon} size={14} /> Offline, showing cached data
        </span>
      {/if}
      {#if project.loaded && !project.error}<span class="muted small-text">{project.packages.length} packages</span>{/if}
      {#if project.manager === "gradle" && missing > 0}
        <button class="with-icon" disabled={project.running} title="Gradle downloads every dependency of {project.current?.name ?? 'the project'}; this runs the build scripts" onclick={() => installAll(project)}>
          <Icon of={DownloadIcon} size={14} /> Download {missing} missing
        </button>
      {/if}
      <button class="with-icon" disabled={project.running || !project.current} title={shortcuts.title("Add a package from the registry", "addPackage")} onclick={() => addPackage(project)}>
        <Icon of={PlusIcon} size={14} /> Add
      </button>
      <div class="update-buttons" role="group" aria-label="Update all">
        {#each UPDATE_BUTTONS as b (b.scope)}
          {@const n = plannedUpdates(project, b.scope).length}
          <button
            class="update-button {b.scope}"
            disabled={project.running || n === 0}
            title={n ? `${b.title}: ${n} ${n === 1 ? "package" : "packages"}` : `${b.title}: none`}
            onclick={() => updateAll(project, b.scope)}
          >
            {b.label}
            <span class="update-count">{n}</span>
          </button>
        {/each}
      </div>
    </div>
    {#if project.error}
      <EmptyState icon={WarnIcon} title="Cannot list the packages" text={project.error} />
    {:else if !project.loaded}
      <div class="rows-loading"><span class="spinner small"></span> Reading the project…</div>
    {:else if project.packages.length === 0}
      <EmptyState icon={PackageIcon} title="No dependencies" text="This workspace's {manifest} declares none." />
    {:else if groups.length === 0}
      <EmptyState icon={SearchIcon} title={onlyUpdates.value && !filter ? "Everything is up to date" : "No package matches"} />
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="packages-scroll" bind:this={grid} tabindex="0" role="grid" aria-label="Packages; arrows select, the menu key shows actions" onkeydown={onKeyDown}>
        <table class="packages-table lanes" class:with-platforms={platforms.length > 1} style:--packages-head="{headHeight}px">
          <colgroup>
            <col class="col-name" />
            {#if platforms.length > 1}<col class="col-platforms" />{/if}
            <col class="col-range" />
            <col class="col-installed" />
            <col class="col-pulls" />
            <col class="col-audit" />
            <col />
          </colgroup>
          <thead bind:offsetHeight={headHeight}>
            <tr>
              <th>Name</th>
              {#if platforms.length > 1}<th title="The Kotlin Multiplatform source sets it is declared in">Platforms</th>{/if}
              <th title="As written in {manifest}, and which updates it lets the package manager install">Range</th>
              <th>Installed</th>
              <th title="How many installed packages come with it, directly or not. The bar compares the dependencies; its bright part is what only this one needs, the dim part is shared with others">Brings in</th>
              <th title="Known vulnerabilities in it or in what it brings in: the worst one, and the package that has it">Audit</th>
              <th title="Newer versions: first the newest the range allows, then the latest when it needs a new range">Updates</th>
            </tr>
          </thead>
          {#each groups as g (g.id)}
            {@const updates = g.packages.filter(hasUpdate).length}
            <tbody>
              <tr class="packages-group" class:closed={!isOpen(g.id)}>
                <th colspan={columns - 1}>
                  <button class="packages-group-toggle" aria-expanded={isOpen(g.id)} onclick={() => toggle(g.id)}>
                    <Icon of={isOpen(g.id) ? ChevronDown : ChevronRight} />
                    <Icon of={g.icon} size={14} />
                    <span class="packages-group-label">{g.label}</span>
                    <span class="badge">{g.packages.length}</span>
                    <span class="packages-group-hint">{g.hint}</span>
                  </button>
                </th>
                <th class="packages-group-count">
                  {#if updates}<span class="packages-group-updates">{updates} {updates === 1 ? "update" : "updates"}</span>{/if}
                </th>
              </tr>
              {#each isOpen(g.id) ? rowsOf(g.id, g.packages) : [] as r (r.key)}
                {#if r.kind === "scope"}
                  {@const scopeUpdates = r.packages.filter(hasUpdate).length}
                  {@const open = scopeOpen(g.id, r.scope)}
                  <tr class="packages-scope">
                    <td colspan={columns - 1}>
                      <button class="packages-scope-toggle" aria-expanded={open} onclick={() => toggleScope(g.id, r.scope)}>
                        <Icon of={open ? ChevronDown : ChevronRight} />
                        <PackageName name={`${r.scope}/`} />
                        <span class="badge">{r.packages.length}</span>
                      </button>
                    </td>
                    <td class="packages-group-count">
                      {#if scopeUpdates}<span class="packages-group-updates">{scopeUpdates} {scopeUpdates === 1 ? "update" : "updates"}</span>{/if}
                    </td>
                  </tr>
                {:else}
                  {@render packageRow(r.p, r.nested)}
                {/if}
              {/each}
            </tbody>
          {/each}
        </table>
      </div>
    {/if}
  </section>
{/snippet}

{#if selected}
  <Split id="details" dir="row" initial={420} min={300} sizeSecond>
    {#snippet first()}{@render list()}{/snippet}
    {#snippet second()}
      {#key packageKey(selected)}
        <DetailsPane pkg={selected} status={project.status(selected)} onClose={() => (project.selected = null)} />
      {/key}
    {/snippet}
  </Split>
{:else}
  {@render list()}
{/if}
