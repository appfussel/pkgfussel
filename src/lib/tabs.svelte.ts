import { api, type OpenedProject } from "./api";
import { app } from "./app.svelte";
import { ProjectState, setActiveProject } from "./project.svelte";

/** A window tab: the start screen or an open project. */
export class ProjectTab {
  readonly key = nextKey++;
  state = $state<ProjectState | null>(null);
  /** Shown as its icon only, in front of the other tabs. */
  iconOnly = $state(false);
}

let nextKey = 1;

const OPEN_KEY = "tabs.open";
const ACTIVE_KEY = "tabs.active";
const ICON_ONLY_KEY = "tabs.iconOnly";

class Tabs {
  list = $state<ProjectTab[]>([new ProjectTab()]);
  active = $state<ProjectTab>(this.list[0]);
  /** A page over all tabs, the settings or the info; picking a tab hides it again. */
  page = $state<"settings" | "info" | null>(null);

  get settings() {
    return this.page === "settings";
  }
  set settings(shown: boolean) {
    if (shown) this.page = "settings";
    else if (this.page === "settings") this.page = null;
  }

  get info() {
    return this.page === "info";
  }
  set info(shown: boolean) {
    if (shown) this.page = "info";
    else if (this.page === "info") this.page = null;
  }

  /** Opens the projects of the last session again, in their tabs. */
  async restore() {
    let roots: string[] = [];
    let index = 0;
    let iconOnly: string[] = [];
    try {
      roots = JSON.parse(localStorage.getItem(OPEN_KEY) ?? "[]");
      index = Number(localStorage.getItem(ACTIVE_KEY) ?? 0);
      iconOnly = JSON.parse(localStorage.getItem(ICON_ONLY_KEY) ?? "[]");
    } catch {
      // Start with an empty tab.
    }
    if (roots.length === 0) return;
    const opened = (await Promise.all(roots.map((r) => api.openProject(r).catch(() => null)))).filter((o): o is OpenedProject => !!o);
    if (opened.length === 0) return;
    const restored = opened.map((o) => this.#tabFor(o));
    for (const tab of restored) tab.iconOnly = iconOnly.includes(tab.state!.root);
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
      const at = Math.max(this.list.indexOf(this.active) + 1, this.#iconOnlyCount());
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
    this.page = null;
    this.active = tab;
    this.#activated();
  }

  /** Puts `tab` at index `to`; tabs shown as icon only stay in front of the others. */
  move(tab: ProjectTab, to: number) {
    const rest = this.list.filter((t) => t !== tab);
    const front = rest.filter((t) => t.iconOnly).length;
    const at = tab.iconOnly ? Math.min(to, front) : Math.max(to, front);
    this.list = [...rest.slice(0, at), tab, ...rest.slice(at)];
    this.#store();
  }

  /** Shows `tab` as its icon only, last of the icon tabs, or with its name again, first of the others. */
  setIconOnly(tab: ProjectTab, iconOnly: boolean) {
    tab.iconOnly = iconOnly;
    this.move(tab, this.#iconOnlyCount() - (iconOnly ? 1 : 0));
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

  #iconOnlyCount() {
    return this.list.filter((t) => t.iconOnly).length;
  }

  #activated() {
    setActiveProject(this.active.state);
    this.#store();
  }

  #store() {
    const open = this.list.filter((t) => t.state);
    localStorage.setItem(OPEN_KEY, JSON.stringify(open.map((t) => t.state!.root)));
    localStorage.setItem(ACTIVE_KEY, String(Math.max(open.indexOf(this.active), 0)));
    localStorage.setItem(ICON_ONLY_KEY, JSON.stringify(open.filter((t) => t.iconOnly).map((t) => t.state!.root)));
  }
}

export const tabs = new Tabs();
