<script lang="ts">
  import Console from "../components/Console.svelte";
  import Icon from "../components/Icon.svelte";
  import ProjectAvatar from "../components/ProjectAvatar.svelte";
  import RefreshButton from "../components/RefreshButton.svelte";
  import Split from "../components/Split.svelte";
  import { AuditIcon, ConsoleIcon, ECOSYSTEM_ICONS, LockIcon, PackageIcon, PlusIcon, ProjectSettingsIcon, SizesIcon, WorkspacesIcon } from "../lib/icons";
  import { addPackage } from "../lib/actions";
  import { usePalette } from "../lib/palette.svelte";
  import { provideProject, useProject, type ProjectState } from "../lib/project.svelte";
  import { managerLabel } from "../lib/projects";
  import { shortcuts, useShortcut } from "../lib/shortcuts.svelte";
  import { ensureTrusted } from "../lib/trust";
  import { app } from "../lib/app.svelte";
  import PackagesView from "./PackagesView.svelte";
  import ProjectSettingsView from "./ProjectSettingsView.svelte";
  import SizesView from "./SizesView.svelte";
  import AuditView from "./AuditView.svelte";
  import WorkspaceList from "./WorkspaceList.svelte";

  let { projectState }: { projectState: ProjectState } = $props();

  // The window is created again when its tab gets another project.
  const initial = () => projectState;
  provideProject(initial());
  const project = useProject();

  useShortcut("refresh", () => project.refresh(true));
  useShortcut("console", () => (project.showConsole = !project.showConsole));
  useShortcut("projectSettings", () => project.show("settings"));
  useShortcut("packages", () => project.show("packages"));
  useShortcut("sizes", () => project.show("sizes"));
  useShortcut("audit", () => project.show("audit"));
  useShortcut("addPackage", () => (project.show("packages"), addPackage(project)));

  const color = $derived(app.styleOf(project.root)?.color);
  usePalette(() => [
    { label: "Add package…", group: "Project", icon: PlusIcon, disabled: (project.running && "A command runs") || (!project.current && "No workspace"), run: () => (project.show("packages"), addPackage(project)) },
    { label: "Show packages", group: "View", icon: PackageIcon, disabled: project.view === "packages" && "Shown", run: () => project.show("packages") },
    { label: "Show sizes", group: "View", icon: SizesIcon, disabled: project.view === "sizes" && "Shown", run: () => project.show("sizes") },
    { label: "Show audit", group: "View", icon: AuditIcon, disabled: project.view === "audit" && "Shown", run: () => project.show("audit") },
    { label: "Check for vulnerabilities again", group: "View", icon: AuditIcon, disabled: project.auditing && "Checking", run: () => (project.show("audit"), project.runAudit(true)) },
    { label: "Project settings", group: "View", icon: ProjectSettingsIcon, disabled: project.view === "settings" && "Shown", run: () => project.show("settings") },
    { label: "Measure sizes again", group: "View", icon: SizesIcon, disabled: !!project.measuring && "Measuring", run: () => (project.show("sizes"), project.measure(true)) },
    {
      label: "Trust this project",
      group: "Project",
      icon: LockIcon,
      disabled: project.trusted && "Trusted",
      run: () => ensureTrusted(project),
    },
  ]);
  const ECOSYSTEM_NAMES = { node: "Node", rust: "Rust", php: "PHP", java: "Java" } as const;
  usePalette(() =>
    project.project.ecosystems.length > 1
      ? project.project.ecosystems.map((e) => ({
          label: `Show ${ECOSYSTEM_NAMES[e.kind]}`,
          group: "Ecosystem",
          icon: ECOSYSTEM_ICONS[e.kind],
          disabled: e.kind === project.ecosystem && "Shown",
          run: () => {
            project.ecosystem = e.kind;
            project.refresh();
          },
        }))
      : [],
  );
  usePalette(() =>
    project.workspaces.length > 1
      ? project.workspaces.map((w) => ({
          label: `Show ${w.name}`,
          group: "Workspace",
          icon: WorkspacesIcon,
          disabled: w.path === project.workspace && "Shown",
          run: () => project.select(w.path),
        }))
      : [],
  );


</script>

{#snippet view()}
  {#if project.view === "sizes"}<SizesView />{:else if project.view === "audit"}<AuditView />{:else}<PackagesView />{/if}
{/snippet}

{#snippet packages()}
  {#if project.view === "settings"}
    <ProjectSettingsView />
  {:else if project.workspaces.length > 1}
    <Split id="workspaces" dir="row" initial={260} min={180}>
      {#snippet first()}<WorkspaceList />{/snippet}
      {#snippet second()}{@render view()}{/snippet}
    </Split>
  {:else}
    {@render view()}
  {/if}
{/snippet}

<div class="project-window">
  <header class="toolbar" class:tinted={!!color} style:--project-color={color || null}>
    <span class="toolbar-project" title={project.root}>
      <ProjectAvatar name={project.project.name} path={project.root} size={20} />
      <strong class="ellipsis">{project.project.name}</strong>
    </span>
    {#each project.project.ecosystems as e (e.kind)}
      <span class="toolbar-manager {e.kind}" title="{ECOSYSTEM_NAMES[e.kind]}, package manager {managerLabel(e)}">
        <Icon of={ECOSYSTEM_ICONS[e.kind]} size={12} />
        {managerLabel(e)}
      </span>
    {/each}
    {#if !project.trusted}
      <button
        class="with-icon toolbar-restricted"
        title="Restricted mode: package manager commands are blocked until you trust this project"
        onclick={() => ensureTrusted(project)}
      >
        <Icon of={LockIcon} size={14} /> Restricted
      </button>
    {/if}
    <span class="spacer"></span>
    <RefreshButton
      onclick={() => project.refresh(true)}
      busy={project.loading || project.checking}
      title={shortcuts.title("Read the project and ask the registry again", "refresh")}
    />
    <button class="icon" class:active={project.showConsole} title={shortcuts.title("Console", "console")} onclick={() => (project.showConsole = !project.showConsole)}>
      <Icon of={ConsoleIcon} />
    </button>
  </header>
  <nav class="tabs">
    {#each project.project.ecosystems as e (e.kind)}
      {@const updates = project.updatesByEcosystem.get(e.kind)}
      <button class={e.kind === project.ecosystem ? "tab active" : "tab"} onclick={() => {
          project.ecosystem = e.kind;
          project.refresh();
        }}>
        <Icon of={ECOSYSTEM_ICONS[e.kind]} size={14} />
        {ECOSYSTEM_NAMES[e.kind]}
        {#if updates === undefined}
          <span class="badge muted" title="Counting the updates of all workspaces…">…</span>
        {:else}
          <span
            class="badge"
            class:muted={updates === 0}
            title={updates === 0
              ? "Everything is up to date, in all workspaces"
              : `${updates} ${updates === 1 ? "package has" : "packages have"} a newer release, in all workspaces`}
          >
            {updates}
          </span>
        {/if}
      </button>
    {/each}
    <span class="spacer"></span>
    <button class={project.view === "packages" ? "tab active" : "tab"} title={shortcuts.title("Packages", "packages")} onclick={() => project.show("packages")}>
      <Icon of={PackageIcon} size={14} /> Packages
    </button>
    <button class={project.view === "sizes" ? "tab active" : "tab"} title={shortcuts.title("Sizes", "sizes")} onclick={() => project.show("sizes")}>
      <Icon of={SizesIcon} size={14} /> Sizes
    </button>
    <button class={project.view === "audit" ? "tab active" : "tab"} title={shortcuts.title("Audit", "audit")} onclick={() => project.show("audit")}>
      <Icon of={AuditIcon} size={14} /> Audit
      {#if project.vulnerable.length}
        {@const worst = project.vulnerable[0].severity}
        <span class="badge severity-badge severity-{worst}" title="Installed packages with known vulnerabilities, the worst {worst}">{project.vulnerable.length}</span>
      {/if}
    </button>
    <button
      class={project.view === "settings" ? "tab active" : "tab"}
      title={shortcuts.title("Project Settings", "projectSettings")}
      onclick={() => project.show("settings")}
    >
      <Icon of={ProjectSettingsIcon} size={14} /> Project Settings
    </button>
  </nav>
  {#if project.showConsole}
    <Split id="console" dir="column" initial={220} min={80} sizeSecond>
      {#snippet first()}<main class="pane">{@render packages()}</main>{/snippet}
      {#snippet second()}<Console onClose={() => (project.showConsole = false)} />{/snippet}
    </Split>
  {:else}
    <main class="pane">{@render packages()}</main>
  {/if}
</div>
