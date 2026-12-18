<script lang="ts">
  import Icon from "uifussel/components/Icon.svelte";
  import SettingsCard from "uifussel/components/SettingsCard.svelte";
  import ShortcutEditor from "../components/ShortcutEditor.svelte";
  import { api, baseName } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { CloseIcon, ConsoleIcon, DownloadIcon, KeyboardIcon, NotesIcon, ThemeIcon, TrustIcon } from "../lib/icons";
  import { shortcuts } from "../lib/shortcuts.svelte";
  import { canInstall, checkForUpdates } from "../lib/updates";
  import { shortPath } from "../lib/projects";
  import { tabs } from "../lib/tabs.svelte";
  import { shell } from "uifussel/lib/shell.svelte";
  import { FLAVORS, setTheme, storedTheme, type Theme } from "uifussel/lib/theme";

  let theme = $state<Theme>(storedTheme());

  const pickTheme = (next: Theme) => {
    theme = next;
    setTheme(next);
  };

  const trusted = $derived(app.settings.trustedProjects ?? []);

  /** The registry settings being edited; saved with the bar at the bottom. */
  let token = $state(app.settings.githubToken ?? "");
  let ttl = $state(app.settings.cacheTtlMinutes ?? 360);
  $effect(() => {
    token = app.settings.githubToken ?? "";
    ttl = app.settings.cacheTtlMinutes ?? 360;
  });
  const dirty = $derived(token !== (app.settings.githubToken ?? "") || ttl !== (app.settings.cacheTtlMinutes ?? 360));

  const save = async () => {
    const minutes = Math.max(0, Math.round(Number(ttl) || 0));
    const saved = await app.run("Save settings", async () => {
      await app.saveSettings({ ...(await api.getSettings()), githubToken: token.trim(), cacheTtlMinutes: minutes });
      return true;
    });
    if (saved) app.notify("success", "Settings saved");
  };

  const discard = () => {
    token = app.settings.githubToken ?? "";
    ttl = app.settings.cacheTtlMinutes ?? 360;
  };

  /** Puts the project back into restricted mode; open tabs of it follow at once. */
  const forget = async (root: string) => {
    const settings = await app.run("Forget trust", async () => {
      const s = await api.getSettings();
      return { ...s, trustedProjects: (s.trustedProjects ?? []).filter((r) => r !== root) };
    });
    if (!settings) return;
    await app.saveSettings(settings);
    tabs.trusted(root, false);
  };

  let version = $state("");
  getVersion().then((v) => (version = v));
  let checking = $state(false);

  const checkNow = async () => {
    checking = true;
    await checkForUpdates(true);
    checking = false;
  };

  /** Saved at once, like the theme. */
  const setGithubNotes = async (on: boolean) => {
    const s = await api.getSettings();
    await app.run("Save settings", () => app.saveSettings({ ...s, githubNotes: on }));
  };

  const setUpdates = async (on: boolean) => {
    const s = await api.getSettings();
    await app.run("Save settings", () => app.saveSettings({ ...s, checkForUpdates: on }));
  };

  const swatches = ["red", "peach", "yellow", "green", "blue", "mauve"];
</script>

{#snippet preview(flavor: string)}
  <span class="theme-preview" data-theme={flavor}>
    {#each swatches as c (c)}
      <i style:background="var(--ctp-{c})"></i>
    {/each}
  </span>
{/snippet}

{#snippet themeCard(id: Theme, name: string, active: boolean, onPick: (theme: Theme) => void)}
  <button class="theme-card{active ? ' active' : ''}" onclick={() => onPick(id)} aria-pressed={active}>
    {#if id === "system"}
      <span class="theme-split">
        {@render preview("latte")}
        {@render preview("mocha")}
      </span>
    {:else}
      {@render preview(id)}
    {/if}
    <span>{name}</span>
  </button>
{/snippet}

<div class="pane settings-host">
  <div class="page settings">
    <div class="settings-column">
      <SettingsCard id="appearance" title="Appearance" icon={ThemeIcon}>
        <div class="settings-item stacked">
          <div class="settings-label">
            <span>Theme</span>
            <span class="settings-hint">System uses Latte or Mocha, following the desktop's light or dark mode. Applies right away.</span>
          </div>
          <div class="theme-cards">
            {#each [...FLAVORS, { id: "system" as const, name: "System" }] as f (f.id)}
              {@render themeCard(f.id, f.name, theme === f.id, pickTheme)}
            {/each}
          </div>
        </div>
        <div class="settings-item">
          <label class="settings-label" for="settings-bar-labels">
            <span>Names under the bar icons</span>
            <span class="settings-hint">Shows the name of each view below its icon in the bars at the sides; without them the bars are narrower.</span>
          </label>
          <div class="settings-control end">
            <input id="settings-bar-labels" type="checkbox" bind:checked={shell.barLabels} />
          </div>
        </div>
      </SettingsCard>

      <SettingsCard id="registry" title="Registries and release notes" icon={NotesIcon}>
        <div class="settings-item">
          <label class="settings-label" for="settings-ttl">
            <span>Cache</span>
            <span class="settings-hint">Minutes registry answers and release notes are used before they are asked for again. Refresh always asks.</span>
          </label>
          <div class="settings-control">
            <div class="settings-inline settings-number">
              <input id="settings-ttl" type="number" min="0" step="30" bind:value={ttl} />
              <span class="muted">minutes</span>
            </div>
          </div>
        </div>
        <div class="settings-item">
          <label class="settings-label" for="settings-github">
            <span>Release notes from GitHub</span>
            <span class="settings-hint">
              Release notes come first from the changelog a package ships. Many packages keep theirs only on GitHub; with this on, their releases and
              changelogs are read from there too, and GitHub learns which packages you look at.
            </span>
          </label>
          <div class="settings-control end">
            <input
              id="settings-github"
              type="checkbox"
              checked={app.settings.githubNotes === true}
              onchange={(e) => setGithubNotes(e.currentTarget.checked)}
            />
          </div>
        </div>
        <div class="settings-item" class:disabled={app.settings.githubNotes !== true}>
          <label class="settings-label" for="settings-token">
            <span>GitHub token</span>
            <span class="settings-hint">
              Optional. GitHub allows 60 requests an hour without a token. A token without any scopes is enough; it is stored in the settings file.
            </span>
          </label>
          <div class="settings-control">
            <input
              id="settings-token"
              type="password"
              autocomplete="off"
              spellcheck="false"
              placeholder="github_pat_…"
              disabled={app.settings.githubNotes !== true}
              bind:value={token}
            />
          </div>
        </div>
      </SettingsCard>

      <SettingsCard id="shortcuts" title="Keyboard shortcuts" icon={KeyboardIcon} collapsed>
        {#snippet actions()}
          <button class="small" onclick={() => shortcuts.resetAll()}>Reset all</button>
        {/snippet}
        <div class="settings-item stacked">
          <span class="settings-hint">Click a shortcut and press the new keys. Changes apply right away.</span>
          <ShortcutEditor />
        </div>
      </SettingsCard>

      <SettingsCard id="updates" title="Updates" icon={DownloadIcon}>
        <div class="settings-item">
          <label class="settings-label" for="settings-updates">
            <span>{canInstall ? "Update automatically" : "Check for updates at start"}</span>
            <span class="settings-hint">
              {canInstall
                ? "Installs a new release at start and offers to restart; otherwise it is used the next time pkgfussel starts."
                : "Asks GitHub for the newest release and shows a link to download it."}
            </span>
          </label>
          <div class="settings-control end">
            <input
              id="settings-updates"
              type="checkbox"
              checked={app.settings.checkForUpdates !== false}
              onchange={(e) => setUpdates(e.currentTarget.checked)}
            />
          </div>
        </div>
        <div class="settings-item">
          <div class="settings-label">
            <span>Version</span>
            <span class="settings-hint">pkgfussel {version}</span>
          </div>
          <div class="settings-control end">
            <button disabled={checking} onclick={checkNow}>{checking ? "Checking…" : "Check now"}</button>
          </div>
        </div>
      </SettingsCard>

      <SettingsCard id="logs" title="Logs" icon={ConsoleIcon}>
        <div class="settings-item">
          <div class="settings-label">
            <span>Log files</span>
            <span class="settings-hint">Errors and crashes are written to one file per day, kept for a week. Attach the latest one to a bug report.</span>
          </div>
          <div class="settings-control end">
            <button onclick={() => app.run("Show log folder", () => api.showLogFolder())}>Show Log Folder</button>
          </div>
        </div>
      </SettingsCard>

      <SettingsCard id="trusted" title="Trusted projects" icon={TrustIcon}>
        <div class="settings-item stacked">
          <span class="settings-hint">Package manager commands run in these without asking. A forgotten one goes back to restricted mode.</span>
          {#if trusted.length === 0}
            <p class="settings-empty">No trusted projects yet</p>
          {:else}
            <ul class="settings-projects">
              {#each trusted as root (root)}
                <li>
                  <span class="settings-project-text">
                    <span class="settings-project-name">{baseName(root)}</span>
                    <span class="ellipsis settings-project-path" title={root}>{shortPath(root)}</span>
                  </span>
                  <button class="icon" title="Forget" onclick={() => forget(root)}><Icon of={CloseIcon} size={14} /></button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      </SettingsCard>
    </div>
  </div>
  {#if dirty}
    <div class="settings-savebar">
      <span>Unsaved changes</span>
      <span class="spacer"></span>
      <button onclick={discard}>Discard</button>
      <button class="primary" onclick={save}>Save</button>
    </div>
  {/if}
</div>
