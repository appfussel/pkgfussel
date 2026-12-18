<script lang="ts">
  import EmptyState from "uifussel/components/EmptyState.svelte";
  import PackageName from "../components/PackageName.svelte";
  import RefreshButton from "uifussel/components/RefreshButton.svelte";
  import Treemap, { type TreeNode } from "../components/Treemap.svelte";
  import type { DirectSize } from "../lib/api";
  import { isJvm } from "../lib/projects";
  import { formatBytes } from "../lib/format";
  import Icon from "uifussel/components/Icon.svelte";
  import { installAll } from "../lib/actions";
  import { DownloadIcon, SizesIcon, WarnIcon } from "../lib/icons";
  import { selectedInView } from "../lib/inView";
  import { packageKey, useProject } from "../lib/project.svelte";
  import { stored } from "uifussel/lib/stored.svelte";

  /** What the dependencies of the picked workspace take: a sortable list and a treemap. */
  const project = useProject();

  type Mode = "own" | "installed";
  type Sort = "name" | "own" | "installed";
  const mode = stored<Mode>("sizes.mode", "installed");
  const shape = stored<"list" | "treemap">("sizes.shape", "treemap");
  let sort = $state<Sort>("installed");
  let descending = $state(true);

  const OWN_HINT = $derived(
    isJvm(project.ecosystem)
      ? project.manager === "gradle"
        ? "The artifact's jar in the Gradle cache, without anything it brings in"
        : "The artifact's jar in the local repository, without anything it brings in"
      : {
          node: "The package's own files, without anything it brings in (the unpacked size from the registry)",
          rust: "The crate's own unpacked sources, without anything it brings in",
          php: "The package's own folder in vendor, without anything it brings in",
        }[project.ecosystem as "node" | "rust" | "php"],
  );

  /** Own: what the registry tells, or the folder alone when it does not. */
  const ownSize = (p: DirectSize) => p.registrySize ?? p.size;
  const measured = $derived((project.sizes?.packages ?? []).filter((p) => !p.linked && !p.missing));
  const others = $derived((project.sizes?.packages ?? []).filter((p) => p.linked || p.missing));
  const missing = $derived(others.filter((p) => !p.linked).length);

  /** The row arrows select; Enter shows its package in the package list. */
  let selected = $state<string | null>(null);
  let table = $state<HTMLDivElement>();

  const step = (by: number) => {
    const at = rows.findIndex((p) => packageKey(p) === selected);
    const next = rows[Math.min(rows.length - 1, Math.max(0, Number.isFinite(by) ? at + by : by > 0 ? rows.length - 1 : 0))];
    if (next) selected = packageKey(next);
    selectedInView(table);
  };

  const showPackage = (key: string) => {
    project.selected = key;
    project.show("packages");
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") step(e.key === "ArrowDown" ? 1 : -1);
    else if (e.key === "Home" || e.key === "End") step(e.key === "Home" ? -Infinity : Infinity);
    else if (e.key === "Enter" && selected) showPackage(selected);
    else if (e.key === "Escape" && selected) selected = null;
    else return;
    e.preventDefault();
  };

  const rows = $derived.by(() => {
    const key = (p: DirectSize) => (sort === "name" ? p.name : sort === "own" ? ownSize(p) : p.installed);
    const sorted = [...measured].sort((a, b) => {
      const [x, y] = [key(a), key(b)];
      const order = typeof x === "string" ? x.localeCompare(y as string) : (x as number) - (y as number);
      return descending ? -order : order;
    });
    return sorted;
  });
  const largest = $derived(Math.max(1, ...measured.map((p) => (mode.value === "own" ? ownSize(p) : p.installed))));

  const sortBy = (s: Sort) => {
    if (sort === s) descending = !descending;
    else [sort, descending] = [s, s !== "name"];
  };

  const version = (v: string | null) => (v ? `@${v}` : "");

  const tree = $derived.by((): TreeNode | null => {
    const report = project.sizes;
    if (!report) return null;
    const name = project.current?.name ?? "workspace";
    if (mode.value === "own") {
      return { id: "root", name, size: 0, children: measured.map((p) => ({ id: `d:${p.section}:${p.name}`, name: p.name, detail: version(p.version), size: ownSize(p) })) };
    }
    // The same name and version can be installed more than once, nested (npm) or once per set of
    // peers (pnpm): the position keeps the ids apart.
    const children: TreeNode[] = measured.map((p) => ({
      id: `d:${p.section}:${p.name}`,
      name: p.name,
      detail: `${version(p.version)} with ${p.exclusive.length} packages only it uses`,
      size: p.size,
      children: p.exclusive.length
        ? [
            { id: `o:${p.section}:${p.name}`, name: p.name, detail: "the package only", size: p.size },
            ...p.exclusive.map((e, i) => ({ id: `e:${p.section}:${p.name}:${i}`, name: e.name, detail: version(e.version), size: e.size })),
          ]
        : undefined,
    }));
    if (report.shared.length) {
      children.push({
        id: "shared",
        name: "Shared",
        detail: "used by more than one dependency",
        size: 0,
        children: report.shared.map((e, i) => ({ id: `s:${i}`, name: e.name, detail: version(e.version), size: e.size })),
      });
    }
    return { id: "root", name, size: 0, children };
  });
</script>

<section class="sizes">
  <div class="bar packages-bar">
    <div class="segmented" role="group" aria-label="Size">
      <button class:active={mode.value === "installed"} title="What it takes on disk together with every package it brings in" onclick={() => (mode.value = "installed")}>With dependencies</button>
      <button class:active={mode.value === "own"} title={OWN_HINT} onclick={() => (mode.value = "own")}>Package only</button>
    </div>
    <div class="segmented" role="group" aria-label="Show as">
      <button class:active={shape.value === "treemap"} onclick={() => (shape.value = "treemap")}>Treemap</button>
      <button class:active={shape.value === "list"} onclick={() => (shape.value = "list")}>List</button>
    </div>
    <span class="spacer"></span>
    {#if project.manager === "gradle" && missing > 0}
      <button class="with-icon" disabled={project.running} title="Gradle downloads every dependency; this runs the build scripts" onclick={() => installAll(project)}>
        <Icon of={DownloadIcon} size={14} /> Download {missing} missing
      </button>
    {/if}
    {#if project.sizes}
      <span class="muted small-text" title="Every file counted once">{project.sizes.count} packages · {formatBytes(project.sizes.total)} on disk</span>
    {/if}
    <RefreshButton onclick={() => project.measure(true)} busy={!!project.measuring} title="Measure again" />
  </div>
  {#if project.measuring && !project.sizes}
    <div class="sizes-progress">
      <span class="spinner small"></span>
      {#if project.measuring.total}
        Measuring {project.measuring.done} of {project.measuring.total} packages…
        <progress max={project.measuring.total} value={project.measuring.done}></progress>
      {:else}
        Finding the installed packages…
      {/if}
    </div>
  {:else if project.sizesError}
    <EmptyState icon={WarnIcon} title="Cannot measure the packages" text={project.sizesError} />
  {:else if project.sizes && measured.length === 0}
    <EmptyState icon={SizesIcon} title="Nothing installed" text="Install the dependencies to see what they take on disk." />
  {:else if project.sizes && shape.value === "treemap" && tree}
    <Treemap root={tree} />
  {:else if project.sizes}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="packages-scroll"
      bind:this={table}
      tabindex="0"
      role="grid"
      aria-label="Sizes; arrows select, Enter shows the package"
      onkeydown={onKeyDown}
    >
      <table class="packages-table sizes-table">
        <thead>
          <tr>
            <th><button class="sort" onclick={() => sortBy("name")}>Name {sort === "name" ? (descending ? "↓" : "↑") : ""}</button></th>
            <th class="number"><button class="sort" onclick={() => sortBy("own")} title={OWN_HINT}>Package only {sort === "own" ? (descending ? "↓" : "↑") : ""}</button></th>
            <th class="number"><button class="sort" onclick={() => sortBy("installed")} title="What it takes on disk together with every package it brings in">With dependencies {sort === "installed" ? (descending ? "↓" : "↑") : ""}</button></th>
            <th class="sizes-bar-cell"></th>
          </tr>
        </thead>
        <tbody>
          {#each rows as p (p.section + p.name)}
            {@const value = mode.value === "own" ? ownSize(p) : p.installed}
            <tr
              class:selected={packageKey(p) === selected}
              title="Double-click to show it in the package list"
              onclick={() => (selected = packageKey(p))}
              ondblclick={() => showPackage(packageKey(p))}
            >
              <td><span class="package-name"><PackageName name={p.name} /><span class="package-origin">{p.version ?? ""}</span></span></td>
              <td class="package-version number" title={p.registrySize === null && project.ecosystem === "node" ? "From disk: the registry does not tell" : undefined}>{formatBytes(ownSize(p))}</td>
              <td class="package-version number">{formatBytes(p.installed)}</td>
              <td class="sizes-bar-cell"><span class="sizes-bar" style:width="{(value / largest) * 100}%"></span></td>
            </tr>
          {/each}
          {#each others as p (p.section + p.name)}
            <tr class="muted">
              <td><PackageName name={p.name} /></td>
              <td colspan="3" class="small-text">{p.linked ? "linked workspace or folder, not measured" : isJvm(project.ecosystem) ? "not downloaded" : "not installed"}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if project.measuring && project.sizes}
    <div class="sizes-progress small"><span class="spinner small"></span> Measuring again…</div>
  {/if}
</section>
