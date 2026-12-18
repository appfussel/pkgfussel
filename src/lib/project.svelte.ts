import { Channel } from "@tauri-apps/api/core";
import { getContext, setContext } from "svelte";
import {
  api,
  errorMessage,
  type EcosystemInfo,
  type EcosystemKind,
  type OpenedProject,
  type Package,
  type Platform,
  type PackageManager,
  type PackageStatus,
  type Project,
  type AuditReport,
  type DependencyGraph,
  type SizeProgress,
  type SizeReport,
  type Workspace,
} from "./api";

/** How a package is found among the statuses: a name can be in two sections. */
export const packageKey = (p: { name: string; section: string }) => `${p.section}\u0000${p.name}`;
import type { PaletteSource } from "./palette.svelte";
import { exposure, pullsIn, vulnerabilities } from "./graph";
import { registryName } from "./versions";

export type ProjectView = "packages" | "sizes" | "audit" | "settings";

/** An open project: its ecosystems, the workspaces of the shown one and the packages of the picked workspace. */
export class ProjectState {
  readonly project: Project;
  /** False in restricted mode, where no package manager command may run. */
  trusted = $state(false);
  ecosystem = $state<EcosystemKind>("node");
  /** The package manager of the shown ecosystem, e.g. Maven or Gradle for Java. */
  get manager(): PackageManager | undefined {
    return this.project.ecosystems.find((e) => e.kind === this.ecosystem)?.packageManager;
  }
  workspaces = $state.raw<Workspace[]>([]);
  /** Path of the picked workspace; `.` is the root. */
  workspace = $state(".");
  packages = $state.raw<Package[]>([]);
  /** The platforms of a multiplatform workspace, parents before children; empty for others. */
  hierarchy = $state.raw<Platform[]>([]);
  /** Why the workspaces or packages could not be read, e.g. Yarn Plug'n'Play. */
  error = $state<string | null>(null);
  loading = $state(false);
  /** Whether the project was read once; until then an empty list says nothing. */
  loaded = $state(false);
  /** What the registry says about the packages, by `packageKey`. */
  statuses = $state.raw<Map<string, PackageStatus>>(new Map());
  checking = $state(false);
  /** Some registry data is old: the registry could not be reached. */
  stale = $state(false);
  /** Why the registry check failed as a whole. */
  checkError = $state<string | null>(null);
  view = $state<ProjectView>("packages");
  /** Set when a config file was changed in the project settings. */
  configChanged = false;
  #overrides = $derived(this.packages.filter((p) => p.section === "overrides"));
  /** The installed packages of the picked workspace and what depends on what; read from disk. */
  graph = $state.raw<DependencyGraph | null>(null);
  /** By package key: what each dependency brings in. */
  pullsIn = $derived(this.graph ? pullsIn(this.graph, this.#overrides) : new Map());
  /** Known vulnerabilities of the installed packages, asked after the update check. */
  audit = $state.raw<AuditReport | null>(null);
  auditing = $state(false);
  auditError = $state<string | null>(null);
  /** The filter of the audit view, set when a dependency's audit cell opens it. */
  auditFilter = $state("");
  vulnerable = $derived(this.audit ? vulnerabilities(this.audit) : []);
  /** By package key: the worst vulnerability each dependency brings in. */
  exposure = $derived(exposure(this.vulnerable, this.#overrides));
  #audits = 0;

  /** The sizes of the picked workspace, measured when the sizes view is first shown. */
  sizes = $state.raw<SizeReport | null>(null);
  sizesError = $state<string | null>(null);
  /** How far measuring is, while it runs. */
  measuring = $state<SizeProgress | null>(null);
  #measures = 0;
  /** Whether a package manager command runs in this project. */
  running = $state(false);
  /** The package the details pane shows, by `packageKey`. */
  selected = $state<string | null>(null);
  /** What the shortcuts do in this project, set by the components that own the actions. */
  readonly commands = new Map<string, () => void>();
  /** What the views add to the command palette (see `usePalette`). */
  readonly paletteSources = new Set<PaletteSource>();
  #reads = 0;

  constructor(opened: OpenedProject) {
    this.project = opened.project;
    this.trusted = opened.trusted;
    this.ecosystem = opened.project.ecosystems[0]?.kind ?? "node";
  }

  get root() {
    return this.project.root;
  }

  /** What detection found for the shown ecosystem. */
  get info(): EcosystemInfo | undefined {
    return this.project.ecosystems.find((e) => e.kind === this.ecosystem);
  }

  get current(): Workspace | undefined {
    return this.workspaces.find((w) => w.path === this.workspace);
  }

  /**
   * By ecosystem: how many dependencies have a newer release, in all workspaces together (a
   * package in several workspaces counts once). Missing while it is being counted.
   */
  updatesByEcosystem = $state.raw<Map<EcosystemKind, number>>(new Map());
  #surveys = 0;

  status(p: Package): PackageStatus | undefined {
    return this.statuses.get(packageKey(p));
  }

  /** Reads the workspaces and the packages of the picked one again; `fresh` asks the registry instead of the cache. */
  refresh = async (fresh = false) => {
    const read = ++this.#reads;
    this.loading = true;
    try {
      const workspaces = await api.workspaces(this.root, this.ecosystem);
      if (read !== this.#reads) return;
      this.workspaces = workspaces;
      if (!workspaces.some((w) => w.path === this.workspace)) this.workspace = ".";
      await this.#readPackages(read);
      this.#check(read, fresh);
      this.#readGraph(read);
      this.runAudit(fresh);
      this.#resetSizes(fresh);
      this.#survey();
    } catch (e) {
      if (read !== this.#reads) return;
      this.workspaces = [];
      this.packages = [];
      this.error = errorMessage(e);
    } finally {
      if (read === this.#reads) {
        this.loading = false;
        this.loaded = true;
      }
    }
  };

  /** Shows the workspace at `path`. */
  select = async (path: string) => {
    if (path === this.workspace) return;
    this.workspace = path;
    this.selected = null;
    const read = ++this.#reads;
    this.loading = true;
    try {
      await this.#readPackages(read);
      this.#check(read, false);
      this.#readGraph(read);
      this.runAudit(false);
      this.#resetSizes(false);
    } catch (e) {
      if (read === this.#reads) this.error = errorMessage(e);
    } finally {
      if (read === this.#reads) this.loading = false;
    }
  };

  async #readPackages(read: number) {
    const workspace = this.current;
    if (!workspace) return;
    api
      .platforms(this.ecosystem, workspace)
      .then((h) => read === this.#reads && (this.hierarchy = h))
      .catch(() => read === this.#reads && (this.hierarchy = []));
    const packages = await api.packages(this.ecosystem, workspace).catch((e) => {
      if (read === this.#reads) {
        this.packages = [];
        this.error = errorMessage(e);
      }
      return null;
    });
    if (read !== this.#reads || !packages) return;
    this.packages = packages;
    this.error = null;
    if (this.selected && !packages.some((p) => packageKey(p) === this.selected)) this.selected = null;
  }

  async #readGraph(read: number) {
    const workspace = this.current;
    if (!workspace) return;
    const graph = await api.dependencies(this.ecosystem, this.root, workspace).catch(() => null);
    if (read === this.#reads) this.graph = graph;
  }

  /** Asks the registries about vulnerabilities of everything installed; `fresh` skips the cache. */
  runAudit = async (fresh = false) => {
    const workspace = this.current;
    if (!workspace) return;
    const run = ++this.#audits;
    this.auditing = true;
    try {
      const report = await api.audit(this.ecosystem, this.root, workspace, fresh);
      if (run !== this.#audits) return;
      this.audit = report;
      this.auditError = null;
    } catch (e) {
      if (run !== this.#audits) return;
      this.audit = null;
      this.auditError = errorMessage(e);
    } finally {
      if (run === this.#audits) this.auditing = false;
    }
  };

  /** Sizes belong to one workspace and install; measured again when shown (the backend keeps them while nothing changed). */
  #resetSizes(fresh: boolean) {
    this.sizes = null;
    this.sizesError = null;
    if (this.view === "sizes") this.measure(fresh);
  }

  /** Measures the sizes of the picked workspace; `fresh` measures even when nothing was installed since. */
  measure = async (fresh = false) => {
    const workspace = this.current;
    if (!workspace) return;
    const run = ++this.#measures;
    const progress = new Channel<SizeProgress>();
    progress.onmessage = (p) => run === this.#measures && (this.measuring = p);
    this.measuring = { done: 0, total: 0 };
    try {
      const report = await api.packageSizes(this.ecosystem, this.root, workspace, fresh, progress);
      if (run !== this.#measures) return;
      this.sizes = report;
      this.sizesError = null;
    } catch (e) {
      if (run === this.#measures) this.sizesError = errorMessage(e);
    } finally {
      if (run === this.#measures) this.measuring = null;
    }
  };

  /** Shows `view`; the sizes are measured the first time. */
  /** The view the project settings were opened from, to go back to. */
  #beforeSettings: ProjectView = "packages";

  /** Opens the project settings, or goes back to the view they were opened from. */
  toggleSettings = () => this.show(this.view === "settings" ? this.#beforeSettings : "settings");

  show = (view: ProjectView) => {
    if (view === "settings" && this.view !== "settings") this.#beforeSettings = this.view;
    // A changed config file can change the registry or the workspaces: read again on the way out.
    if (this.view === "settings" && view !== "settings" && this.configChanged) {
      this.configChanged = false;
      this.refresh(true);
    }
    this.view = view;
    if (view === "sizes" && !this.sizes && !this.measuring) this.measure();
  };

  /** Counts the updates of every ecosystem of the project, one workspace after the other. */
  async #survey() {
    const run = ++this.#surveys;
    for (const { kind } of this.project.ecosystems) {
      const names = new Set<string>();
      try {
        for (const workspace of await api.workspaces(this.root, kind)) {
          const packages = await api.packages(kind, workspace);
          const fromRegistry = packages.filter((p) => registryName(p) !== null);
          if (!fromRegistry.length) continue;
          const report = await api.checkUpdates(kind, this.root, workspace, false);
          for (const s of report.packages) if (s.update !== "none") names.add(s.name);
          if (run !== this.#surveys) return;
        }
      } catch {
        continue;
      }
      if (run !== this.#surveys) return;
      this.updatesByEcosystem = new Map(this.updatesByEcosystem).set(kind, names.size);
    }
  }

  /** Asks the registry about the packages shown; runs on after the list is there. */
  async #check(read: number, fresh: boolean) {
    const workspace = this.current;
    if (!workspace || this.error) {
      this.statuses = new Map();
      return;
    }
    this.checking = true;
    try {
      const report = await api.checkUpdates(this.ecosystem, this.root, workspace, fresh);
      if (read !== this.#reads) return;
      this.statuses = new Map(report.packages.map((s) => [packageKey(s), s]));
      this.stale = report.stale;
      this.checkError = null;
    } catch (e) {
      if (read !== this.#reads) return;
      this.statuses = new Map();
      this.checkError = errorMessage(e);
    } finally {
      if (read === this.#reads) this.checking = false;
    }
  }
}

const KEY = Symbol("project");
let active: ProjectState | null = null;

/** Gives the components below the calling one their project; a window per open tab calls it. */
export function provideProject(state: ProjectState) {
  setContext(KEY, state);
}

/** The project of the shown tab; dialogs are mounted outside the tabs and use it. */
export function setActiveProject(state: ProjectState | null) {
  active = state;
}

/** The project of the calling component's tab; only during component init inside a project window or its dialogs. */
export function useProject(): ProjectState {
  const state = getContext<ProjectState | undefined>(KEY) ?? active;
  if (!state) throw new Error("useProject without an open project");
  return state;
}
