<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import EmptyState from "uifussel/components/EmptyState.svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import RefreshButton from "uifussel/components/RefreshButton.svelte";
  import type { Section, Severity } from "../lib/api";
  import { SEVERITIES, SEVERITY_LABELS, worse } from "../lib/graph";
  import { changeable, setVersion } from "../lib/actions";
  import { AuditIcon, ChevronDown, ChevronRight, SearchIcon, TrustIcon, UpdateIcon, WarnIcon } from "../lib/icons";
  import { selectedInView } from "../lib/inView";
  import { useProject } from "../lib/project.svelte";
  import { useShortcut } from "../lib/shortcuts.svelte";
  import { stored } from "uifussel/lib/stored.svelte";

  const project = useProject();

  /** The severities hidden, so new ones show by default. */
  const hidden = stored<Severity[]>("audit.hidden", []);
  const reach = stored<"all" | "runtime" | "dev">("audit.reach", "all");
  const directOnly = stored("audit.directOnly", false);
  let open = $state<Set<string>>(new Set());

  const RUNTIME: Section[] = ["dependencies", "optionalDependencies", "peerDependencies"];
  const reaches = (section: Section) =>
    reach.value === "all" || (reach.value === "runtime" ? RUNTIME.includes(section) : section === "devDependencies" || section === "buildDependencies");

  /** One row per advisory and affected install, with only the ways the filters keep. */
  const rows = $derived.by(() => {
    const words = project.auditFilter.trim().toLowerCase();
    return project.vulnerable.flatMap((v) => {
      const via = v.via.filter((w) => reaches(w.root.section) && (!directOnly.value || w.path.length === 1));
      if (!via.length) return [];
      return v.advisories
        .filter((a) => !hidden.value.includes(a.severity))
        .filter(
          (a) =>
            !words ||
            [v.name, a.title, a.id, ...a.cwe, ...via.map((w) => w.root.name)].some((t) => t.toLowerCase().includes(words)),
        )
        .map((a) => ({ key: `${v.node}:${a.id}`, v, a, via }));
    });
  });

  type Row = (typeof rows)[number];

  /** The rows per installed version, each advisory once, however many copies are installed. */
  const groups = $derived.by(() => {
    const out = new Map<string, { key: string; first: Row; rows: Row[]; by: Set<string>; severities: [Severity, number][] }>();
    for (const r of rows) {
      const key = `${r.v.name}@${r.v.version}`;
      let g = out.get(key);
      if (!g) out.set(key, (g = { key, first: r, rows: [], by: new Set(), severities: [] }));
      if (!g.rows.some((x) => x.a.id === r.a.id)) g.rows.push(r);
      if (worse(r.a.severity, g.first.a.severity) > 0) g.first = r;
      for (const n of roots(r.via)) if (n !== r.v.name) g.by.add(n);
    }
    for (const g of out.values()) {
      const n = new Map<Severity, number>();
      for (const r of g.rows) n.set(r.a.severity, (n.get(r.a.severity) ?? 0) + 1);
      g.severities = [...n].sort((a, b) => worse(b[0], a[0]));
    }
    return [...out.values()];
  });

  /** Counts for the severity buttons, with the other filters applied. */
  const counts = $derived.by(() => {
    const out = new Map<Severity, number>();
    for (const v of project.vulnerable) {
      if (!v.via.some((w) => reaches(w.root.section) && (!directOnly.value || w.path.length === 1))) continue;
      for (const a of v.advisories) out.set(a.severity, (out.get(a.severity) ?? 0) + 1);
    }
    return out;
  });

  const toggleSeverity = (s: Severity) =>
    (hidden.value = hidden.value.includes(s) ? hidden.value.filter((x) => x !== s) : [...hidden.value, s]);
  const toggle = (key: string) => {
    const next = new Set(open);
    if (!next.delete(key)) next.add(key);
    open = next;
  };
  /** The group arrows select; Enter, Space and the side arrows open and close it. */
  let selected = $state<string | null>(null);
  let table = $state<HTMLDivElement>();
  let input = $state<HTMLInputElement>();
  useShortcut("filter", () => input?.focus());

  const step = (by: number) => {
    const at = groups.findIndex((g) => g.key === selected);
    const next = groups[Math.min(groups.length - 1, Math.max(0, Number.isFinite(by) ? at + by : by > 0 ? groups.length - 1 : 0))];
    if (next) selected = next.key;
    selectedInView(table);
  };

  const setOpen = (key: string, to: boolean) => open.has(key) !== to && toggle(key);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") step(e.key === "ArrowDown" ? 1 : -1);
    else if (e.key === "Home" || e.key === "End") step(e.key === "Home" ? -Infinity : Infinity);
    else if ((e.key === "Enter" || e.key === " ") && selected) toggle(selected);
    else if ((e.key === "ArrowRight" || e.key === "ArrowLeft") && selected) setOpen(selected, e.key === "ArrowRight");
    else if (e.key === "Escape" && selected) selected = null;
    else return;
    e.preventDefault();
  };

  const roots = (via: { root: { name: string } }[]) => [...new Set(via.map((w) => w.root.name))];
  /** The workspace's own entry for a vulnerable package, when it can be set to another version. */
  const own = (name: string) => project.packages.find((p) => p.name === name && changeable(p));
</script>

<section class="audit">
  <div class="bar packages-bar">
    <label class="search-box packages-filter">
      <Icon of={SearchIcon} />
      <input bind:this={input} placeholder="Filter by package, title, GHSA or CWE" bind:value={project.auditFilter} onkeydown={(e) => e.key === "Escape" && (project.auditFilter = "")} />
    </label>
    <div class="severity-filter" role="group" aria-label="Severity">
      {#each SEVERITIES.filter((s) => s !== "info" || counts.get("info")) as s (s)}
        {@const n = counts.get(s) ?? 0}
        <button
          class="severity-toggle severity-{s}"
          class:off={hidden.value.includes(s)}
          aria-pressed={!hidden.value.includes(s)}
          title={hidden.value.includes(s) ? `Show ${SEVERITY_LABELS[s].toLowerCase()} ones` : `Hide ${SEVERITY_LABELS[s].toLowerCase()} ones`}
          onclick={() => toggleSeverity(s)}
        >
          {SEVERITY_LABELS[s]} <span class="severity-count">{n}</span>
        </button>
      {/each}
    </div>
    <div class="segmented" role="group" aria-label="Brought in by">
      <button class:active={reach.value === "all"} onclick={() => (reach.value = "all")}>All</button>
      <button class:active={reach.value === "runtime"} title="Brought in by runtime, peer or optional dependencies" onclick={() => (reach.value = "runtime")}>Runtime</button>
      <button class:active={reach.value === "dev"} title="Brought in by development dependencies" onclick={() => (reach.value = "dev")}>Development</button>
    </div>
    <label class="check" title="Only packages the manifest names itself, not what they bring in">
      <input type="checkbox" bind:checked={directOnly.value} />
      Direct only
    </label>
    <span class="spacer"></span>
    {#if project.audit}
      <span class="muted small-text" title="Different packages asked about">{project.audit.checked} packages checked</span>
    {/if}
    {#if project.audit?.stale}
      <span class="packages-note" title="A registry could not be reached; refresh to try again"><Icon of={WarnIcon} size={14} /> Cached</span>
    {/if}
    <RefreshButton onclick={() => project.runAudit(true)} busy={project.auditing} title="Ask the registries again" />
  </div>
  {#if project.audit?.problems.length}
    <div class="audit-problems">
      {#each project.audit.problems as p (p)}<span><Icon of={WarnIcon} size={13} /> {p}</span>{/each}
    </div>
  {/if}
  {#if project.auditing && !project.audit}
    <div class="sizes-progress"><span class="spinner small"></span> Asking the registries about vulnerabilities…</div>
  {:else if project.auditError}
    <EmptyState icon={WarnIcon} title="Cannot check for vulnerabilities" text={project.auditError} />
  {:else if project.audit && project.vulnerable.length === 0}
    <EmptyState icon={TrustIcon} title="No known vulnerabilities" text="None of the {project.audit.checked} installed packages has a published advisory." />
  {:else if project.audit && rows.length === 0}
    <EmptyState icon={AuditIcon} title="Nothing matches" text="The filters hide every known vulnerability." />
  {:else if project.audit}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="packages-scroll"
      bind:this={table}
      tabindex="0"
      role="grid"
      aria-label="Vulnerabilities; arrows select, Enter opens and closes"
      onkeydown={onKeyDown}
    >
      <table class="audit-table">
        <colgroup>
          <col class="col-severity" />
          <col class="col-package" />
          <col />
          <col class="col-fixed" />
          <col class="col-via" />
        </colgroup>
        <thead>
          <tr>
            <th>Severity</th>
            <th>Package</th>
            <th>Vulnerability</th>
            <th title="The first newer release this advisory does not affect">Fixed in</th>
            <th title="The dependencies of the workspace that bring it in">Brought in by</th>
          </tr>
        </thead>
        <tbody>
          {#each groups as g (g.key)}
            {@const isOpen = open.has(g.key)}
            {@const fix = g.first.v.fix}
            {@const pkg = g.first.v.direct && fix ? own(g.first.v.name) : undefined}
            <tr class="audit-row audit-group severity-{g.first.a.severity}" class:open={isOpen} class:selected={selected === g.key} onclick={() => ((selected = g.key), toggle(g.key))}>
              <td class="audit-severities">
                <span class="audit-toggle"><Icon of={isOpen ? ChevronDown : ChevronRight} /></span>
                {#each g.severities as [sev, n] (sev)}
                  <span class="severity-badge severity-{sev}" title="{n} {SEVERITY_LABELS[sev].toLowerCase()}">{SEVERITY_LABELS[sev]}{#if g.severities.length > 1 || n > 1}&nbsp;{n}{/if}</span>
                {/each}
              </td>
              <td class="ellipsis"><span class="audit-package">{g.first.v.name}</span> <span class="audit-version">{g.first.v.version}</span></td>
              <td class="ellipsis" title={g.rows.map((r) => r.a.title).join("\n")}>
                {#if g.rows.length > 1}<span class="audit-count">{g.rows.length} vulnerabilities</span>{/if}
                {g.first.a.title}
              </td>
              <td class="ellipsis">
                {#if fix}<span class="audit-fixed" title="The first release free of all of them">{fix}</span>{:else}<span class="muted">No fix yet</span>{/if}
              </td>
              <td class="ellipsis" title={[...g.by].join(", ")}>
                {#if g.first.v.direct}<span class="audit-direct">direct</span>{/if}
                {[...g.by].join(", ")}
              </td>
            </tr>
            {#if isOpen}
              <tr class="audit-details severity-{g.first.a.severity}">
                <td colspan="5">
                  <ul class="audit-list">
                    {#each g.rows as r (r.key)}
                      <li class="severity-{r.a.severity}">
                        <span class="severity-badge">{SEVERITY_LABELS[r.a.severity]}</span>
                        {#if r.a.fixed}<span class="audit-fixed">fixed in {r.a.fixed}</span>{:else}<span class="muted">no fix yet</span>{/if}
                        {#if r.a.url}
                          <button class="link audit-list-title" title="{r.a.id}: {r.a.vulnerable}" onclick={() => r.a.url && openUrl(r.a.url)}>{r.a.title}</button>
                        {:else}
                          <span class="audit-list-title" title="{r.a.id}: {r.a.vulnerable}">{r.a.title}</span>
                        {/if}
                      </li>
                    {/each}
                  </ul>
                  {#if pkg && fix}
                    <button class="with-icon audit-update" disabled={project.running} onclick={() => pkg && setVersion(project, pkg, fix)}>
                      <Icon of={UpdateIcon} size={13} /> Update to {fix}
                    </button>
                  {/if}
                </td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>
