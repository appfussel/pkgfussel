<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import EmptyState from "uifussel/components/EmptyState.svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import PackageName from "../components/PackageName.svelte";
  import { api, errorMessage, type Package, type PackageDetails, type PackageStatus, type ReleaseNotes } from "../lib/api";
  import { AuditIcon, CloseIcon, DependenciesIcon, LinkIcon, NotesIcon, PackageIcon, UpdateIcon, WarnIcon } from "../lib/icons";
  import { openLinks, renderMarkdown } from "../lib/markdown";
  import { changeRange, changeable, setVersion } from "../lib/actions";
  import { packageKey, useProject } from "../lib/project.svelte";
  import DependencyTree from "../components/DependencyTree.svelte";
  import DetailsSection from "../components/DetailsSection.svelte";
  import { SEVERITY_LABELS } from "../lib/graph";
  import { explainRange } from "../lib/ranges";
  import { registryName } from "../lib/versions";

  /** Versions, links and release notes of one package; the notes run from the installed version to the picked one. */
  let { pkg, status, onClose }: { pkg: Package; status: PackageStatus | undefined; onClose: () => void } = $props();

  const project = useProject();
  const name = $derived(registryName(pkg));

  let details = $state<PackageDetails | null>(null);
  let detailsError = $state<string | null>(null);
  /** The version the release notes lead up to; the latest until another one is picked. */
  let target = $state<string | null>(null);
  let notes = $state<ReleaseNotes | null>(null);
  let notesError = $state<string | null>(null);
  let notesLoading = $state(false);
  let allVersions = $state(false);

  $effect(() => {
    if (!name) return;
    api.packageDetails(project.ecosystem, project.root, name, false).then(
      (d) => (details = d),
      (e) => (detailsError = errorMessage(e)),
    );
  });

  const versions = $derived(details?.versions ?? []);
  const latest = $derived(status?.latest ?? details?.latest ?? null);
  const shownTarget = $derived(target ?? latest);
  /** Index in the newest-first list; a higher one is older. */
  const age = (v: string | null | undefined) => (v ? versions.findIndex((x) => x.version === v) : -1);
  /** Notes start after the installed version, when the target is newer; else they show the target alone. */
  const from = $derived.by(() => {
    const installed = pkg.installed;
    if (!installed || !shownTarget || installed === shownTarget) return null;
    const [i, t] = [age(installed), age(shownTarget)];
    return i >= 0 && t >= 0 && t < i ? installed : null;
  });

  let reads = 0;
  $effect(() => {
    const to = shownTarget;
    const since = from;
    if (!name || !to || !details) return;
    const read = ++reads;
    notesLoading = true;
    notesError = null;
    api.releaseNotes(project.ecosystem, project.root, name, since, to, false).then(
      (n) => read === reads && ((notes = n), (notesLoading = false)),
      (e) => read === reads && ((notesError = errorMessage(e)), (notesLoading = false)),
    );
  });

  const VISIBLE = 30;
  const listed = $derived.by(() => {
    if (allVersions || versions.length <= VISIBLE) return versions;
    // The marked versions stay in view even when they are old.
    const keep = new Set([pkg.installed, status?.wanted, latest, shownTarget]);
    return versions.filter((v, i) => i < VISIBLE || keep.has(v.version));
  });

  const node = $derived(project.graph?.roots.find((r) => packageKey(r) === packageKey(pkg))?.node ?? null);
  const pulls = $derived(project.pullsIn.get(packageKey(pkg)));
  const directDeps = $derived(node !== null && project.graph ? project.graph.nodes[node].deps.length : 0);
  const risk = $derived(new Map(project.vulnerable.map((v) => [v.node, v.severity])));
  /** Vulnerabilities in it or in what it brings in, with the way there. */
  const exposed = $derived(
    project.vulnerable.flatMap((v) => {
      const via = v.via.find((w) => packageKey(w.root) === packageKey(pkg));
      return via ? [{ v, path: via.path }] : [];
    }),
  );

  const date = (iso: string | null | undefined) => (iso ? new Date(iso).toLocaleDateString() : "");
  const links = $derived(
    [
      { label: "Homepage", url: details?.homepage },
      { label: "Repository", url: details?.repository },
      { label: "Registry", url: details?.page },
    ].filter((l): l is { label: string; url: string } => !!l.url && /^https?:\/\//.test(l.url)),
  );
</script>

<aside class="details">
  <header class="panel-header details-header">
    <PackageName name={pkg.name} />
    {#if name && name !== pkg.name}<span class="muted ellipsis">→ {name}</span>{/if}
    <span class="spacer"></span>
    <button class="icon" title="Close (Esc)" onclick={onClose}><Icon of={CloseIcon} size={14} /></button>
  </header>
  {#if !name}
    <EmptyState icon={PackageIcon} title="Not from a registry" text="It comes from {pkg.source.type === 'workspace' ? 'another workspace' : `a ${pkg.source.type} source`}: {pkg.declared}" />
  {:else if detailsError}
    <EmptyState icon={WarnIcon} title="Cannot read the registry" text={detailsError} />
  {:else if !details}
    <div class="rows-loading"><span class="spinner small"></span> Loading…</div>
  {:else}
    <div class="details-body">
      {#if details.description}<p class="details-description">{details.description}</p>{/if}
      {#if links.length}
        <div class="details-links">
          {#each links as l (l.label)}
            <button class="link with-icon" title={l.url} onclick={() => openUrl(l.url)}><Icon of={LinkIcon} size={13} /> {l.label}</button>
          {/each}
        </div>
      {/if}
      <dl class="details-facts">
        <dt>Installed</dt>
        <dd>{pkg.installed ?? "not installed"}</dd>
        <dt>In range</dt>
        <dd>{status?.wanted ?? "–"} <span class="muted">({pkg.declared})</span></dd>
        <dt>Allows</dt>
        <dd class="details-range-note">
          {explainRange(pkg.declared, pkg.source, project.ecosystem).short}: {explainRange(pkg.declared, pkg.source, project.ecosystem).long}
          {#if changeable(pkg)}<button class="link" disabled={project.running} onclick={() => changeRange(project, pkg)}>Change</button>{/if}
        </dd>
        <dt>Latest</dt>
        <dd>{latest ?? "–"}</dd>
        {#if details.license}<dt>License</dt><dd>{details.license}</dd>{/if}
      </dl>
      {#if status?.deprecated}
        <p class="details-deprecated"><Icon of={WarnIcon} size={14} /> {pkg.installed ?? "This version"} is deprecated: {status.deprecated}</p>
      {/if}
      {#if details.stale}<p class="muted small-text">Offline: these details come from the cache.</p>{/if}
      {#if shownTarget && shownTarget !== pkg.installed && changeable(pkg)}
        <button class="primary with-icon details-install" disabled={project.running} onclick={() => shownTarget && setVersion(project, pkg, shownTarget)}>
          <Icon of={UpdateIcon} size={14} />
          {pkg.installed && from ? "Update to" : "Install"}
          {shownTarget}
        </button>
      {/if}
      {#if exposed.length}
        <DetailsSection id="vulnerabilities">
          {#snippet head()}
            <Icon of={AuditIcon} size={14} /> Vulnerabilities <span class="badge">{exposed.reduce((n, e) => n + e.v.advisories.length, 0)}</span>
          {/snippet}
          <ul class="details-advisories">
            {#each exposed as { v, path } (v.node)}
              {#each v.advisories as a (a.id)}
                <li class="severity-{a.severity}">
                  <span class="severity-badge">{SEVERITY_LABELS[a.severity]}</span>
                  {#if a.url}
                    <button class="link details-advisory-title" title={a.url} onclick={() => a.url && openUrl(a.url)}>{a.title}</button>
                  {:else}
                    <span class="details-advisory-title">{a.title}</span>
                  {/if}
                  <span class="details-advisory-where">
                    {v.name} {v.version}{#if path.length > 1}, via {path.slice(0, -1).join(" › ")}{/if}; affects {a.vulnerable}, {a.fixed ? `fixed in ${a.fixed}` : "no fix yet"}
                  </span>
                </li>
              {/each}
            {/each}
          </ul>
        </DetailsSection>
      {/if}
      {#if node !== null && project.graph}
        <DetailsSection id="dependencies">
          {#snippet head()}
            <Icon of={DependenciesIcon} size={14} /> Dependencies
            <span class="badge">{directDeps}</span>
            {#if pulls?.total}<span class="muted small-text">{pulls.total} in all, {pulls.only} only for it</span>{/if}
          {/snippet}
          {#if project.graph.nodes[node].deps.length}
            <DependencyTree graph={project.graph} {node} {risk} />
          {:else}
            <p class="muted small-text">It needs no other packages.</p>
          {/if}
        </DetailsSection>
      {/if}

      <DetailsSection id="versions">
        {#snippet head()}
          Versions <span class="badge">{versions.length}</span>
        {/snippet}
        <ul class="details-versions">
          {#each listed as v (v.version)}
            <li>
              <button
                class="details-version{v.version === shownTarget ? ' active' : ''}{v.deprecated ? ' deprecated' : ''}"
                title={v.deprecated ? `Deprecated: ${v.deprecated}` : "Show the release notes up to this version"}
                onclick={() => (target = v.version)}
              >
                <span class="details-version-number">{v.version}</span>
                {#if v.version === pkg.installed}<span class="details-tag installed">installed</span>{/if}
                {#if v.version === status?.wanted && v.version !== latest}<span class="details-tag">in range</span>{/if}
                {#if v.version === latest}<span class="details-tag latest">latest</span>{/if}
                <span class="spacer"></span>
                <span class="details-version-date">{date(v.published)}</span>
              </button>
            </li>
          {/each}
        </ul>
        {#if listed.length < versions.length}
          <button class="link" onclick={() => (allVersions = true)}>Show all {versions.length} versions</button>
        {/if}
      </DetailsSection>

      <DetailsSection id="notes">
        {#snippet head()}
          <Icon of={NotesIcon} size={14} />
          Release notes
          <span class="muted details-range">{from ? `${from} → ${shownTarget}` : shownTarget}</span>
        {/snippet}
        {#if notesLoading}
          <div class="rows-loading"><span class="spinner small"></span> Loading release notes…</div>
        {:else if notesError}
          <p class="muted">{notesError}</p>
        {:else if notes && notes.notes.length === 0}
          <p class="muted">{notes.message ?? "No release notes found"}</p>
          {#if notes.url}<button class="link" onclick={() => notes?.url && openUrl(notes.url)}>Open the repository</button>{/if}
        {:else if notes}
          <p class="muted small-text">
            From {notes.source === "githubReleases" ? "GitHub Releases" : "the changelog"}
            {#if notes.url}· <button class="link" onclick={() => notes?.url && openUrl(notes.url)}>open</button>{/if}
          </p>
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="details-notes" onclick={openLinks}>
            {#each notes.notes as n (n.version)}
              <article class="details-note">
                <header>
                  <strong>{n.title}</strong>
                  <span class="muted small-text">{date(n.date)}</span>
                </header>
                <div class="markdown-body">{@html renderMarkdown(n.body)}</div>
              </article>
            {/each}
          </div>
        {/if}
      </DetailsSection>
    </div>
  {/if}
</aside>
