import { Channel } from "@tauri-apps/api/core";
import AddPackageDialog, { type Addition } from "../dialogs/AddPackageDialog.svelte";
import RangeDialog from "../dialogs/RangeDialog.svelte";
import UpdatesDialog from "../dialogs/UpdatesDialog.svelte";
import { api, type AppError, type Change, type Package, type PackageStatus, type ProcessEvent, type UpdateKind } from "./api";
import { isJvm } from "./projects";
import { app } from "./app.svelte";
import { dialogs } from "uifussel/lib/dialogs.svelte";
import { shell } from "uifussel/lib/shell.svelte";
import type { ProjectState } from "./project.svelte";
import { ensureTrusted } from "./trust";
import { registryName } from "./versions";

/** A change as the confirmation lists it. */
export type PlannedChange = Change & { from: string | null; kind: UpdateKind };

/** Which updates "update all" takes. */
export type UpdateScope = "patch" | "minor" | "major";

const isCancelled = (e: unknown) => (e as AppError)?.kind === "cancelled";

/**
 * Runs package manager commands in `project`: asks for trust first, shows them in the console,
 * lets the busy card cancel them and reads the workspace again afterwards.
 */
/** `fresh` measures and checks everything again afterwards, also what looks unchanged. */
async function runCommands(
  project: ProjectState,
  label: string,
  done: string,
  call: (events: Channel<ProcessEvent>) => Promise<null>,
  fresh = false,
) {
  if (project.running || !(await ensureTrusted(project))) return;
  const events = new Channel<ProcessEvent>();
  let running: number | null = null;
  events.onmessage = (e) => {
    if (e.type === "started") {
      running = e.id;
      app.log("action", e.command);
    } else {
      app.log(e.error ? "error" : "output", e.text);
    }
  };
  project.running = true;
  shell.console = true;
  app.onCancel = () => running !== null && api.cancelProcess(running);
  try {
    const ok = await app.run(label, () => call(events).then(() => true), { quiet: isCancelled });
    if (ok) app.notify("success", done);
  } finally {
    app.onCancel = null;
    project.running = false;
    await project.refresh(fresh);
  }
}

/** Lets the package manager download everything the workspace declares, without changing it. */
export async function installAll(project: ProjectState) {
  const workspace = project.current;
  if (!workspace) return;
  await runCommands(
    project,
    `Download the dependencies of ${workspace.name}`,
    `The dependencies of ${workspace.name} are downloaded`,
    (events) => api.install(project.ecosystem, project.root, workspace, events),
    true,
  );
}

export async function applyChanges(project: ProjectState, changes: Change[], label: string, done: string) {
  const workspace = project.current;
  if (!workspace || changes.length === 0) return;
  await runCommands(project, label, done, (events) => api.applyChanges(project.ecosystem, project.root, workspace, changes, events));
}

/** Sets one package to `version`. */
/** What the backend knows `p` by: an override by its key, which says where it applies. */
const keyOf = (p: Package) => (p.source.type === "override" ? p.source.target : p.name);

export const setVersion = (project: ProjectState, p: Package, version: string) =>
  applyChanges(project, [{ name: keyOf(p), section: p.section, version }], `Install ${p.name}@${version}`, `${p.name} is now at ${version}`);

/** Asks for a new range for `p`, writes it and installs what it allows. */
export async function changeRange(project: ProjectState, p: Package) {
  const workspace = project.current;
  if (!workspace || !changeable(p)) return;
  const range = await dialogs.show(RangeDialog, (close: (range: string | null) => void) => ({
    pkg: p,
    status: project.status(p) ?? null,
    ecosystem: project.ecosystem,
    onClose: close,
  }));
  if (!range) return;
  await runCommands(project, `Set ${p.name} to ${range}`, `${p.name} is now declared as ${range}`, (events) =>
    api.setRange(project.ecosystem, project.root, workspace, keyOf(p), p.section, range, events),
  );
}

export async function addPackage(project: ProjectState) {
  const workspace = project.current;
  if (!workspace || project.running) return;
  const addition = await dialogs.show(AddPackageDialog, (close: (addition: Addition | null) => void) => ({
    ecosystem: project.ecosystem,
    manager: project.manager,
    hierarchy: project.hierarchy,
    root: project.root,
    workspace: workspace.name,
    declared: project.packages,
    onClose: close,
  }));
  if (!addition) return;
  const { name, section, range, platforms } = addition;
  await runCommands(project, `Add ${name} ${range}`, `${name} added to ${workspace.name}`, (events) =>
    api.addPackage(project.ecosystem, project.root, workspace, name, section, range, platforms, events),
  );
}

export async function removePackages(project: ProjectState, packages: Package[]) {
  const workspace = project.current;
  packages = packages.filter((p) => p.section !== "overrides");
  if (!workspace || packages.length === 0) return;
  const names = packages.map((p) => p.name);
  const what = names.length === 1 ? names[0] : `${names.length} packages`;
  const from = project.manager === "gradle" ? `the build script of ${workspace.name}` : isJvm(project.ecosystem) ? `the pom.xml of ${workspace.name}` : `${workspace.name} and from ${{ node: "node_modules", rust: "Cargo.lock", php: "vendor" }[project.ecosystem as "node" | "rust" | "php"]}`;
  const sure = await dialogs.confirm(`Remove ${what}?`, `${names.join(", ")} will be removed from ${from}.`, "Remove", true);
  if (!sure) return;
  await runCommands(project, `Remove ${what}`, `Removed ${what}`, (events) =>
    api.removePackages(project.ecosystem, project.root, workspace, names, events),
  );
}

/** Whether a package can be changed with the package manager: from a registry, not a catalog. */
export const changeable = (p: Package) =>
  ((p.source.type === "registry" || p.source.type === "override") && registryName(p) !== null) ||
  // Maven writes a managed version where it is managed, Gradle where it is declared; Kotlin's own
  // libraries follow the Kotlin plugin.
  (p.source.type === "catalog" && p.name.includes(":") && p.source.catalog !== "the Kotlin plugin");

/** The version "update all" sets `p` to in `scope`, if any. */
function target(p: Package, s: PackageStatus | undefined, scope: UpdateScope): { version: string; kind: UpdateKind } | null {
  if (!s || !changeable(p)) return null;
  if (scope === "major") return s.latest && s.update !== "none" ? { version: s.latest, kind: s.update } : null;
  const version = scope === "patch" ? s.newestPatch : s.newestMinor;
  if (!version) return null;
  const kind: UpdateKind = scope === "patch" || version === s.newestPatch ? "patch" : "minor";
  return { version, kind };
}

export function plannedUpdates(project: ProjectState, scope: UpdateScope): PlannedChange[] {
  return project.packages.flatMap((p) => {
    const t = target(p, project.status(p), scope);
    return t ? [{ name: keyOf(p), section: p.section, version: t.version, from: p.installed, kind: t.kind }] : [];
  });
}

const SCOPE_LABELS: Record<UpdateScope, string> = { patch: "patch updates", minor: "minor and patch updates", major: "all updates" };

/** Lists the updates of `scope`, lets the user pick and applies them. */
export async function updateAll(project: ProjectState, scope: UpdateScope) {
  const planned = plannedUpdates(project, scope);
  if (planned.length === 0) {
    app.notify("info", `No ${SCOPE_LABELS[scope]}`);
    return;
  }
  const chosen = await dialogs.show(UpdatesDialog, (close: (changes: PlannedChange[] | null) => void) => ({
    title: `Apply ${SCOPE_LABELS[scope]}`,
    changes: planned,
    workspace: project.current?.name ?? "",
    onClose: close,
  }));
  if (!chosen?.length) return;
  const n = chosen.length === 1 ? chosen[0].name : `${chosen.length} packages`;
  await applyChanges(
    project,
    chosen.map(({ name, section, version }) => ({ name, section, version })),
    `Update ${n}`,
    `Updated ${n}`,
  );
}
