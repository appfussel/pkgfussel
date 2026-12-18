import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { app } from "./app.svelte";
import { errorMessage } from "./api";
import { stored } from "uifussel/lib/stored.svelte";

export const REPO = "https://github.com/appfussel/pkgfussel";
const LATEST = "https://api.github.com/repos/appfussel/pkgfussel/releases/latest";

/** The portable Windows build cannot replace itself, so there it only links to the download. */
export const canInstall = !navigator.userAgent.includes("Windows");

/** A version the user chose not to hear about again (Windows only, elsewhere it installs). */
const skipped = stored<string | null>("updates.skipped", null);

/** `1.2.3` or `v1.2.3` as numbers, to compare part by part. */
const parts = (version: string) => version.replace(/^v/, "").split(/[.-]/).slice(0, 3).map((p) => Number(p) || 0);

const isNewer = (latest: string, current: string) => {
  const [a, b] = [parts(latest), parts(current)];
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] > b[i];
  return false;
};

/** The newest published release, if it is newer than this one. */
async function newerRelease(): Promise<string | null> {
  const response = await fetch(LATEST, { headers: { Accept: "application/vnd.github+json" } });
  if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
  const version = ((await response.json()) as { tag_name: string }).tag_name.replace(/^v/, "");
  return isNewer(version, await getVersion()) ? version : null;
}

const offerDownload = (version: string, text = `pkgfussel ${version} is available`) =>
  app.notify("info", text, [
    { label: "Download", run: () => openUrl(`${REPO}/releases/tag/v${version}`) },
    ...(canInstall ? [] : [{ label: "Skip", run: () => (skipped.value = version) }]),
  ]);

/** Downloads and installs a newer release, then offers to restart; it is used at the next start anyway. */
async function install(manual: boolean) {
  const update = await check();
  if (!update) {
    if (manual) app.notify("success", "pkgfussel is up to date");
    return;
  }
  app.log("action", `Updating pkgfussel to ${update.version}`);
  try {
    await update.downloadAndInstall();
  } catch (e) {
    // E.g. the AppImage lies in a folder it may not write to.
    app.log("error", errorMessage(e));
    offerDownload(update.version, `pkgfussel ${update.version} could not be installed: ${errorMessage(e)}`);
    return;
  }
  app.notify("success", `pkgfussel ${update.version} is installed`, { label: "Restart now", run: () => relaunch() });
}

/** Tells the user about a newer release and links to it, as long as they did not skip it. */
async function hint(manual: boolean) {
  const version = await newerRelease();
  if (!version) {
    if (manual) app.notify("success", "pkgfussel is up to date");
  } else if (manual || skipped.value !== version) {
    offerDownload(version);
  }
}

/**
 * Looks for a newer release: installs it where the app can replace itself, otherwise links to it.
 * The check at start stays silent when nothing is new and when GitHub cannot be reached.
 */
export async function checkForUpdates(manual = false) {
  try {
    await (canInstall ? install(manual) : hint(manual));
  } catch (e) {
    app.log("error", `Update check failed: ${errorMessage(e)}`);
    if (manual) app.notify("error", `Could not check for updates: ${errorMessage(e)}`);
  }
}
