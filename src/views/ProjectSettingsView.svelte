<script lang="ts" module>
  /** Lines that hold a login: `_authToken`, `_auth`, `_password`, `npmAuthToken`, `token = …`. */
  const SECRET = /(_authToken|_auth|_password|npmAuthToken|npmAuthIdent|^\s*token\s*=|<password>\s*(?!\$\{)[^<\s])/im;
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import ConfigForm from "../components/ConfigForm.svelte";
  import Icon from "uifussel/components/Icon.svelte";
  import JavaPicker from "../components/JavaPicker.svelte";
  import ProjectStyleEditor from "../components/ProjectStyleEditor.svelte";
  import SettingsCard from "uifussel/components/SettingsCard.svelte";
  import { api, errorMessage, type ConfigFile, type ConfigValue, type EcosystemKind } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { dialogs } from "uifussel/lib/dialogs.svelte";
  import { ConfigIcon, ECOSYSTEM_ICONS, JavaIcon, LockIcon, ThemeIcon, TrustIcon, WarnIcon } from "../lib/icons";
  import { useProject } from "../lib/project.svelte";
  import { isJvm, managerLabel } from "../lib/projects";
  import { tabs } from "../lib/tabs.svelte";
  import { ensureTrusted } from "../lib/trust";

  /** Settings that apply to the open project only. */
  const project = useProject();
  const root = project.root;
  const name = project.project.name;

  // Appearance applies right away, like the tabs.
  const style = $derived({ image: "", background: "", color: "", ...app.styleOf(root) });

  // Config files: the ones the package managers of every ecosystem of the project read, whichever
  // ecosystem is shown; each with its own draft until saved.
  let files = $state<ConfigFile[] | null>(null);
  /** By file name: the ecosystem a file belongs to. */
  let kinds = $state<Record<string, EcosystemKind>>({});
  const kindOf = (f: ConfigFile) => kinds[f.name] ?? project.ecosystem;
  const ecosystems = project.project.ecosystems;
  const USER_FILES: Record<EcosystemKind, string> = { node: "~/.npmrc", rust: "~/.cargo/config.toml", php: "~/.config/composer/config.json", java: "~/.m2/settings.xml", kotlin: "~/.m2/settings.xml" };
  // Maven does not merge: a settings.xml given with --settings stands in for the user's. Gradle
  // reads both, and the user's gradle.properties wins.
  const userFiles = $derived(ecosystems.filter((e) => !isJvm(e.kind)).map((e) => USER_FILES[e.kind]));
  const maven = ecosystems.some((e) => e.packageManager === "maven");
  const gradle = ecosystems.some((e) => e.packageManager === "gradle");
  let filesError = $state<string | null>(null);
  let picked = $state<string | null>(null);
  let drafts = $state<Record<string, string>>({});
  let saving = $state(false);
  /** Form or text, per file; a file that cannot be read as settings shows its text. */
  let asText = $state<Record<string, boolean>>({});
  const textMode = (f: ConfigFile) => !f.entries || !!asText[f.name] || dirty(f);

  const file = $derived(files?.find((f) => f.name === picked) ?? files?.[0] ?? null);
  const draft = $derived(file ? (drafts[file.name] ?? file.content) : "");
  const dirty = (f: ConfigFile) => drafts[f.name] !== undefined && drafts[f.name] !== f.content;
  const secret = $derived(SECRET.test(draft) || (file?.name === "auth.json" && draft.trim() !== ""));

  const loadFiles = async () => {
    try {
      const all: ConfigFile[] = [];
      const owners: Record<string, EcosystemKind> = {};
      for (const { kind } of ecosystems) {
        for (const f of await api.configFiles(kind, root)) {
          if (owners[f.name]) continue;
          owners[f.name] = kind;
          all.push(f);
        }
      }
      files = all;
      kinds = owners;
      filesError = null;
    } catch (e) {
      filesError = errorMessage(e);
    }
  };

  const discard = (f: ConfigFile) => {
    const { [f.name]: _, ...rest } = drafts;
    drafts = rest;
  };

  const write = async (f: ConfigFile, content: string | null, label: string, done: string) => {
    saving = true;
    const ok = await app.run(label, async () => {
      await api.saveConfigFile(kindOf(f), root, f.name, content);
      return true;
    });
    saving = false;
    if (!ok) return;
    discard(f);
    await loadFiles();
    app.notify("success", done);
    project.configChanged = true;
  };

  const setComment = async (f: ConfigFile, key: string[], comment: string | null) => {
    saving = true;
    const ok = await app.run(`Change the comment of ${key.join(".")} in ${f.name}`, async () => {
      await api.setConfigComment(kindOf(f), root, f.name, key, comment);
      return true;
    });
    await loadFiles();
    saving = false;
    if (ok) project.configChanged = true;
  };

  const setValue = async (f: ConfigFile, key: string[], value: ConfigValue | null) => {
    saving = true;
    const ok = await app.run(`Change ${key.join(".")} in ${f.name}`, async () => {
      await api.setConfigValue(kindOf(f), root, f.name, key, value);
      return true;
    });
    await loadFiles();
    saving = false;
    if (ok) project.configChanged = true;
  };

  const save = (f: ConfigFile) => write(f, draft, `Save ${f.name}`, `${f.name} saved`);

  const remove = async (f: ConfigFile) => {
    if (f.section) {
      const go = await dialogs.confirm(`Remove the ${f.section} section?`, `The ${f.section} section is taken out of ${f.name}, the rest of the file stays. The package manager then uses its defaults and your user settings.`, "Remove", true);
      if (go) await write(f, null, `Remove ${f.section} from ${f.name}`, `${f.section} removed from ${f.name}`);
      return;
    }
    const go = await dialogs.confirm(`Delete ${f.name}?`, `${f.name} is deleted from ${root}. The package manager then uses its defaults and your user settings.`, "Delete", true);
    if (go) await write(f, null, `Delete ${f.name}`, `${f.name} deleted`);
  };

  const onEditorKey = (e: KeyboardEvent) => {
    if (file && e.ctrlKey && e.key === "s") {
      e.preventDefault();
      if (dirty(file)) save(file);
    }
  };

  // Trust.
  const revoke = async () => {
    const go = await dialogs.confirm(
      "Revoke trust?",
      `Package manager commands stop running in ${name} until you trust it again.`,
      "Revoke",
      true,
    );
    if (!go) return;
    const done = await app.run("Revoke trust", async () => {
      await api.untrustProject(root);
      return true;
    });
    if (!done) return;
    tabs.trusted(root, false);
    app.reloadSettings();
  };

  onMount(loadFiles);
</script>

<div class="pane settings-host">
  <div class="page settings">
    <div class="settings-column">
      <div class="project-settings-header">
        <span class="project-settings-name">{name}</span>
        <span class="ellipsis project-settings-path" title={root}>{root}</span>
      </div>

      <SettingsCard id="project-appearance" title="Appearance" icon={ThemeIcon}>
        <div class="settings-item stacked">
          <ProjectStyleEditor {root} {name} {style} onChange={(s) => app.setStyle(root, s)} />
        </div>
      </SettingsCard>

      <SettingsCard id="project-config" title="Package manager config" icon={ConfigIcon}>
        {#snippet actions()}
          {#if file && dirty(file)}
            <button class="small" disabled={saving} onclick={() => discard(file)}>Discard</button>
            <button class="small primary" disabled={saving} onclick={() => save(file)}>{file.exists ? "Save" : "Create"}</button>
          {/if}
        {/snippet}
        {#if filesError}
          <p class="settings-empty">Cannot read the config files: {filesError}</p>
        {:else if files && file}
          <div class="settings-item stacked">
            <span class="settings-hint">
              Read from the project folder.
              {#if userFiles.length}
                Your user settings
                {#each userFiles as f, i (f)}{#if i}{" and "}{/if}<code>{f}</code>{/each}
                fill in what these leave out.
              {/if}
              {#if maven}
                Maven uses <code>{USER_FILES.java}</code> unless <code>.mvn/maven.config</code> passes <code>--settings</code>; then that file alone counts.
              {/if}
              {#if gradle}
                What <code>~/.gradle/gradle.properties</code> sets wins over the project's.
              {/if}
            </span>
            <div class="config-groups" role="tablist" aria-label="Config files">
              {#each ecosystems as e (e.kind)}
                {@const own = files.filter((f) => kindOf(f) === e.kind)}
                {#if own.length}
                  <div class="config-group">
                    <span class="toolbar-manager config-group-label {e.kind}">
                      <Icon of={ECOSYSTEM_ICONS[e.kind]} size={12} />
                      {managerLabel(e)}
                    </span>
                    <div class="config-files">
                      {#each own as f (f.name)}
                        <button
                          role="tab"
                          aria-selected={f === file}
                          class="config-file"
                          class:active={f === file}
                          class:missing={!f.exists}
                          title={f.about}
                          onclick={() => (picked = f.name)}
                        >
                          <span class="mono">{f.name}{#if f.section}<span class="config-file-section"> › {f.section}</span>{/if}</span>
                          <span class="config-state" class:dirty={dirty(f)} class:exists={f.exists}>
                            <span class="config-dot"></span>
                            {dirty(f) ? "not saved" : f.exists ? "in use" : "not created"}
                          </span>
                        </button>
                      {/each}
                    </div>
                  </div>
                {/if}
              {/each}
            </div>
            <div class="config-about">
              <span>{file.about}</span>
              <span class="spacer"></span>
              {#if file.exists}<button class="link danger-text" disabled={saving} onclick={() => remove(file)}>{file.section ? "Remove section…" : "Delete file…"}</button>{/if}
              <div class="segmented" role="group" aria-label="Show as">
                <button class:active={!textMode(file)} disabled={!file.entries || dirty(file)} title={file.problem ?? (dirty(file) ? "Save or discard the text first" : undefined)} onclick={() => (asText = { ...asText, [file.name]: false })}>Form</button>
                <button class:active={textMode(file)} onclick={() => (asText = { ...asText, [file.name]: true })}>Text</button>
              </div>
            </div>
            {#if file.problem}
              <span class="config-secret"><Icon of={WarnIcon} size={13} /> {file.problem}. Fix it as text to use the form again.</span>
            {/if}
            {#if !textMode(file)}
              {@const shown = file}
              {#key shown.name}
                <ConfigForm
                  file={shown}
                  pm={ecosystems.find((e) => e.kind === kindOf(shown))?.packageManager}
                  busy={saving}
                  onSet={(key, value) => setValue(shown, key, value)}
                  onComment={(key, comment) => setComment(shown, key, comment)}
                  onText={() => (asText = { ...asText, [shown.name]: true })}
                />
              {/key}
            {:else}
              <textarea
                class="config-editor"
                spellcheck="false"
                autocomplete="off"
                rows="12"
                placeholder={file.exists ? "Empty" : file.section ? `No ${file.section} section in ${file.name} yet. Type a JSON object here and add it.` : `No ${file.name} yet. Type here and create it.`}
                value={draft}
                oninput={(e) => (drafts = { ...drafts, [file.name]: e.currentTarget.value })}
                onkeydown={onEditorKey}
              ></textarea>
            {/if}
            {#if secret}
              <span class="config-secret">
                <Icon of={WarnIcon} size={13} />
                {#if file?.name === "auth.json"}
                  This holds logins. Keep auth.json out of Git, or pass them in the <code>COMPOSER_AUTH</code> environment variable.
                {:else}
                  This holds a login. Keep the file out of Git, or read the token from an environment variable like <code>${"{NPM_TOKEN}"}</code>.
                {/if}
              </span>
            {/if}
          </div>
        {:else}
          <div class="rows-loading"><span class="spinner small"></span> Loading…</div>
        {/if}
      </SettingsCard>

      {#if ecosystems.some((e) => isJvm(e.kind))}
        <SettingsCard id="project-java" title="Java" icon={JavaIcon}>
          <JavaPicker {root} />
        </SettingsCard>
      {/if}

      <SettingsCard id="project-trust" title="Trust" icon={TrustIcon}>
        <div class="settings-item">
          {#if project.trusted}
            <div class="settings-label">
              <span>Trusted</span>
              <span class="settings-hint">The package manager runs here without asking, with the scripts of the packages it installs.</span>
            </div>
            <div class="settings-control">
              <button class="danger" onclick={revoke}>Revoke trust…</button>
            </div>
          {:else}
            <div class="settings-label">
              <span>Restricted mode</span>
              <span class="settings-hint">Packages and the registry can be read, but no package manager command runs until you trust the project.</span>
            </div>
            <div class="settings-control">
              <button class="with-icon" onclick={() => ensureTrusted(project)}><Icon of={LockIcon} size={14} /> Trust…</button>
            </div>
          {/if}
        </div>
      </SettingsCard>
    </div>
  </div>
</div>
