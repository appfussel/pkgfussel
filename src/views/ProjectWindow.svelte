<script lang="ts">
  import ActivityBar, { type ActivityItem } from "uifussel/components/ActivityBar.svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import ProjectAvatar from "../components/ProjectAvatar.svelte";
  import RefreshButton from "uifussel/components/RefreshButton.svelte";
  import Split from "uifussel/components/Split.svelte";
  import { AuditIcon, ECOSYSTEM_ICONS, LockIcon, PackageIcon, PlusIcon, ProjectSettingsIcon, SizesIcon, WorkspacesIcon } from "../lib/icons";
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
  const ECOSYSTEM_NAMES = { node: "Node", rust: "Rust", php: "PHP", java: "Java", kotlin: "Kotlin" } as const;

  const ecosystemItems = $derived(
    project.project.ecosystems.map((e): ActivityItem => {
      const updates = project.updatesByEcosystem.get(e.kind);
      return {
        id: e.kind,
        icon: ECOSYSTEM_ICONS[e.kind],
        label: ECOSYSTEM_NAMES[e.kind],
        badge: updates === undefined ? "…" : updates || undefined,
        badgeClass: updates === undefined ? "muted" : undefined,
        badgeTitle:
          updates === undefined
            ? "Counting the updates of all workspaces…"
            : `${updates} ${updates === 1 ? "package has" : "packages have"} a newer release, in all workspaces`,
      };
    }),
  );
  const viewItems = $derived.by((): ActivityItem[] => {
    const worst = project.vulnerable[0]?.severity;
    return [
      { id: "packages", icon: PackageIcon, label: "Packages", title: shortcuts.title("Packages", "packages") },
      { id: "sizes", icon: SizesIcon, label: "Sizes", title: shortcuts.title("Sizes", "sizes") },
      {
        id: "audit",
        icon: AuditIcon,
        label: "Audit",
        title: shortcuts.title("Audit", "audit"),
        badge: project.vulnerable.length || undefined,
        // The severity class only sets --severity; its badge look is for lists, not for the icon bar.
        badgeClass: worst && `severity-${worst}`,
        badgeColor: worst && "var(--severity)",
        badgeTitle: worst && `Installed packages with known vulnerabilities, the worst ${worst}`,
      },
    ];
  });
  const showEcosystem = (kind: string) => {
    project.ecosystem = kind as typeof project.ecosystem;
    project.refresh();
  };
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

<div class="project-window" class:project-tinted={!!color} style:--project-color={color || null}>
  <header class="toolbar">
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
  </header>
  <div class="with-bars">
    <ActivityBar side="left" items={ecosystemItems} active={project.ecosystem} onSelect={showEcosystem} ariaLabel="Ecosystems" />
    <main class="pane bars-content">{@render packages()}</main>
    <ActivityBar side="right" items={viewItems} active={project.view} onSelect={(id) => project.show(id as typeof project.view)} ariaLabel="Views" />
  </div>
</div>
