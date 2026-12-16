import { api, type OpenedProject } from "./api";
import { app } from "./app.svelte";
import { ProjectState, setActiveProject } from "./project.svelte";

/** A window tab: the start screen or an open project. */
export class ProjectTab {
  readonly key = nextKey++;
  state = $state<ProjectState | null>(null);
}

let nextKey = 1;

const OPEN_KEY = "tabs.open";
const ACTIVE_KEY = "tabs.active";

class Tabs {
  list = $state<ProjectTab[]>([new ProjectTab()]);
  active = $state<ProjectTab>(this.list[0]);
  /** The settings page shows over the tabs; picking a tab hides it again. */
  settings = $state(false);

  /** Opens the projects of the last session again, in their tabs. */
  async restore() {
    let roots: string[] = [];
    let index = 0;
    try {
      roots = JSON.parse(localStorage.getItem(OPEN_KEY) ?? "[]");
      index = Number(localStorage.getItem(ACTIVE_KEY) ?? 0);
    } catch {
      // Start with an empty tab.
    }
    if (roots.length === 0) return;
    const opened = (await Promise.all(roots.map((r) => api.openProject(r).catch(() => null)))).filter((o): o is OpenedProject => !!o);
    if (opened.length === 0) return;
    const restored = opened.map((o) => this.#tabFor(o));
    this.list = restored;
    this.active = restored[Math.min(Math.max(index, 0), restored.length - 1)];
    this.#activated();
    app.reloadSettings();
  }

  /** Shows the project at `path`: its tab when it is open already, else in `tab` (the shown one by default), replacing what it showed. */
  async open(path: string, tab: ProjectTab | "new" = this.active) {
    const opened = await app.run("Open project", () => api.openProject(path));
    if (!opened) return;
    const existing = this.list.find((t) => t.state?.root === opened.project.root);
    if (existing) {
      // An empty tab that only led here is not needed any more.
      if (tab !== "new" && tab !== existing && !tab.state) this.list = this.list.filter((t) => t !== tab);
      this.select(existing);
    } else if (tab === "new") {
      const created = this.#tabFor(opened);
      const at = this.list.indexOf(this.active) + 1;
      this.list = [...this.list.slice(0, at), created, ...this.list.slice(at)];
      this.select(created);
    } else {
      tab.state = new ProjectState(opened);
      tab.state.refresh();
      this.select(tab);
    }
    // Recent projects changed in the backend.
    app.reloadSettings();
  }

  /** Lifts restricted mode in every tab of the project at `root`. */
  trusted(root: string, trusted = true) {
    for (const tab of this.list) if (tab.state?.root === root) tab.state.trusted = trusted;
  }

  /** A new tab with the start screen. */
  add() {
    const tab = new ProjectTab();
    this.list = [...this.list, tab];
    this.select(tab);
  }

  close(tab: ProjectTab) {
    const index = this.list.indexOf(tab);
    const rest = this.list.filter((t) => t !== tab);
    if (rest.length === 0) rest.push(new ProjectTab());
    this.list = rest;
    if (this.active === tab) this.active = rest[Math.min(index, rest.length - 1)];
    this.#activated();
  }

  select(tab: ProjectTab) {
    this.settings = false;
    this.active = tab;
    this.#activated();
  }

  /** The tab `step` places to the right of the shown one, wrapping around. */
  cycle(step: number) {
    const n = this.list.length;
    this.select(this.list[(((this.list.indexOf(this.active) + step) % n) + n) % n]);
  }

  #tabFor(opened: OpenedProject): ProjectTab {
    const tab = new ProjectTab();
    tab.state = new ProjectState(opened);
    tab.state.refresh();
    return tab;
  }

  #activated() {
    setActiveProject(this.active.state);
    const open = this.list.filter((t) => t.state);
    localStorage.setItem(OPEN_KEY, JSON.stringify(open.map((t) => t.state!.root)));
    localStorage.setItem(ACTIVE_KEY, String(Math.max(open.indexOf(this.active), 0)));
  }
}

export const tabs = new Tabs();
