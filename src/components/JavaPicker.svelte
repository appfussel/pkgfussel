<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import { api, errorMessage, type JavaChoice, type Jdk } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { OpenFolderIcon, WarnIcon } from "../lib/icons";
  import Dropdown from "uifussel/components/Dropdown.svelte";
  import Icon from "uifussel/components/Icon.svelte";

  let { root }: { root: string } = $props();

  /** Dropdown values: "" picks automatically, OTHER asks for a folder, anything else is a JDK's home. */
  const OTHER = "\u0000other";

  let choice = $state<JavaChoice | null>(null);
  let loadError = $state<string | null>(null);
  /** The chosen JDK when it is none of the installed ones. */
  let custom = $state<Jdk | null>(null);
  let customError = $state<string | null>(null);
  let other = $state(false);
  let path = $state("");
  let checking = $state(false);

  const chosen = $derived(app.settings.projectJava?.[root] ?? "");
  const known = $derived([...(choice?.installed ?? []), ...(custom && !choice?.installed.some((j) => j.home === custom?.home) ? [custom] : [])]);
  const options = $derived(["", ...known.map((j) => j.home), OTHER]);
  const value = $derived(other ? OTHER : chosen);
  const picked = $derived(known.find((j) => j.home === chosen) ?? null);
  const shown = $derived(picked ?? (chosen === "" ? (choice?.automatic ?? null) : null));
  const tooNew = (j: Jdk) => !!choice?.newest && j.feature > choice.newest;

  const describe = (j: Jdk) => `Java ${j.version}${j.vendor ? ` · ${j.vendor}` : ""}`;
  const labelOf = (v: string) => {
    if (v === OTHER) return "Other folder…";
    if (v === "") return choice?.automatic ? `Automatic: ${describe(choice.automatic)}` : "Automatic";
    const j = known.find((k) => k.home === v);
    if (!j) return v;
    return tooNew(j) ? `${describe(j)} (too new for Gradle ${choice?.gradle})` : describe(j);
  };

  const save = (home: string) =>
    app.updateSettings((s) => {
      const { [root]: _, ...rest } = s.projectJava ?? {};
      return { ...s, projectJava: home ? { ...rest, [root]: home } : rest };
    });

  const pick = (v: string) => {
    if (v === OTHER) {
      other = true;
      path = custom?.home ?? "";
      return;
    }
    other = false;
    customError = null;
    save(v);
  };

  const browse = async () => {
    const folder = await open({ title: "Choose the JDK folder", directory: true });
    if (typeof folder === "string") {
      path = folder;
      await use();
    }
  };

  const use = async () => {
    if (!path.trim()) return;
    checking = true;
    customError = null;
    try {
      const jdk = await api.jdkAt(path.trim());
      custom = jdk;
      other = false;
      await save(jdk.home);
    } catch (e) {
      customError = errorMessage(e);
    } finally {
      checking = false;
    }
  };

  onMount(async () => {
    try {
      choice = await api.javaChoice(root);
      if (chosen && !choice.installed.some((j) => j.home === chosen)) {
        custom = await api.jdkAt(chosen).catch((e) => {
          customError = `${chosen}: ${errorMessage(e)}`;
          return null;
        });
      }
    } catch (e) {
      loadError = errorMessage(e);
    }
  });
</script>

<div class="settings-item">
  <div class="settings-label">
    <span>Java</span>
    <span class="settings-hint">
      What Gradle and Maven run on here. Automatic takes the default Java{#if choice?.newest}, or the newest installed one Gradle {choice.gradle} supports
        (up to Java {choice.newest}) when the default is newer{/if}.
    </span>
  </div>
  <div class="settings-control">
    {#if loadError}
      <span class="danger-text small-text"><Icon of={WarnIcon} size={12} /> {loadError}</span>
    {:else}
      <Dropdown {value} {options} {labelOf} onChange={pick} label="Java" disabled={!choice} />
      {#if customError}
        <span class="settings-hint danger-text"><Icon of={WarnIcon} size={12} /> {customError}</span>
      {:else if choice?.setByBuild}
        <span class="settings-hint"><Icon of={WarnIcon} size={12} /> The build sets <code>org.gradle.java.home</code>; Gradle runs on that one whatever is chosen here.</span>
      {:else if picked && tooNew(picked)}
        <span class="settings-hint danger-text"><Icon of={WarnIcon} size={12} /> Gradle {choice?.gradle} runs on Java up to {choice?.newest}; builds will likely fail on Java {picked.feature}.</span>
      {:else if shown}
        <span class="settings-hint ellipsis" title={shown.home}>{shown.home}</span>
      {/if}
    {/if}
  </div>
</div>
{#if other}
  <div class="settings-item">
    <label class="settings-label" for="java-path">
      <span>JDK folder</span>
      <span class="settings-hint">The folder JAVA_HOME would name, the one with <code>bin/java</code> and a <code>release</code> file.</span>
    </label>
    <div class="settings-control">
      <div class="settings-inline">
        <input id="java-path" type="text" spellcheck="false" placeholder="/path/to/jdk" bind:value={path} onkeydown={(e) => e.key === "Enter" && use()} />
        <button class="with-icon" onclick={browse}><Icon of={OpenFolderIcon} size={14} /> Browse…</button>
        <button disabled={checking || !path.trim()} onclick={use}>Use</button>
      </div>
    </div>
  </div>
{/if}
