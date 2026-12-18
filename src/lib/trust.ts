import TrustDialog from "../dialogs/TrustDialog.svelte";
import { api } from "./api";
import { app } from "./app.svelte";
import { dialogs } from "uifussel/lib/dialogs.svelte";
import type { ProjectState } from "./project.svelte";
import { tabs } from "./tabs.svelte";

/**
 * Whether package manager commands may run in `project`: asks the user first while it is in
 * restricted mode. Call it before every command.
 */
export async function ensureTrusted(project: ProjectState): Promise<boolean> {
  if (project.trusted) return true;
  const root = project.root;
  const trust = await dialogs.show(TrustDialog, (close: (trusted: boolean) => void) => ({ root, onClose: close }));
  if (!trust) return false;
  const done = await app.run("Trust project", async () => {
    await api.trustProject(root);
    return true;
  });
  if (!done) return false;
  tabs.trusted(root);
  app.reloadSettings();
  return true;
}
