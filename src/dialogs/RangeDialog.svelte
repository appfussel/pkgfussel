<script lang="ts" module>
  import type { EcosystemKind } from "../lib/api";
  import { isJvm } from "../lib/projects";

  export type RangeKind = "exact" | "patch" | "minor" | "atLeast" | "any";

  export const KINDS: readonly RangeKind[] = ["exact", "patch", "minor", "atLeast", "any"];
  /** How each kind is written; Cargo reads a bare version as `^` and needs `=` for an exact one. Composer's `~` on a full version is patch only. */
  export const PREFIXES: Record<EcosystemKind, Record<RangeKind, string>> = {
    node: { exact: "", patch: "~", minor: "^", atLeast: ">=", any: "" },
    rust: { exact: "=", patch: "~", minor: "", atLeast: ">=", any: "" },
    php: { exact: "", patch: "~", minor: "^", atLeast: ">=", any: "" },
    java: { exact: "", patch: "", minor: "", atLeast: "", any: "" },
    kotlin: { exact: "", patch: "", minor: "", atLeast: "", any: "" },
  };
  /** The range of `kind` from `version` on, written the way the ecosystem writes it. */
  export function writeRange(ecosystem: EcosystemKind, kind: RangeKind, version: string): string {
    if (!isJvm(ecosystem)) return kind === "any" ? "*" : `${PREFIXES[ecosystem][kind]}${version}`;
    // Maven: a plain version is taken as it is, anything else is an interval.
    const [major, minor] = version.split(/[.-]/).map((p) => Number(p) || 0);
    switch (kind) {
      case "exact":
        return version;
      case "patch":
        return `[${version},${major}.${minor + 1})`;
      case "minor":
        return `[${version},${major + 1})`;
      case "atLeast":
        return `[${version},)`;
      case "any":
        return "[0,)";
    }
  }

  export const LABELS: Record<RangeKind, string> = {
    exact: "Exactly this version",
    patch: "Patch updates",
    minor: "Minor and patch updates",
    atLeast: "This version or newer",
    any: "Any version",
  };

  export type Channel = "release" | "alpha" | "beta" | "rc" | "other";

  const CHANNELS: readonly Channel[] = ["release", "alpha", "beta", "rc", "other"];
  const CHANNEL_LABELS: Record<Channel, string> = {
    release: "None, a release",
    alpha: "Alpha",
    beta: "Beta",
    rc: "Release candidate",
    other: "Other tag",
  };

  /** The pre-release part of a version, as a channel and a number, or as it is written. */
  type Pre = { channel: Channel; number: string; text: string };
  const NO_PRE: Pre = { channel: "release", number: "", text: "" };
  const TAG = /^[0-9A-Za-z.-]+$/;

  function readPre(pre: string | undefined): Pre {
    if (!pre) return NO_PRE;
    const m = /^(alpha|beta|rc)(?:[.-]?(\d+))?$/i.exec(pre);
    if (m) return { channel: m[1].toLowerCase() as Channel, number: m[2] ?? "", text: "" };
    return { channel: "other", number: "", text: pre };
  }

  /** `-rc.4` and the like; `null` while the tag is not valid yet. */
  function writePre(pre: Pre): string | null {
    if (pre.channel === "release") return "";
    if (pre.channel === "other") return TAG.test(pre.text) ? `-${pre.text}` : null;
    if (pre.number && !/^\d+$/.test(pre.number)) return null;
    return pre.number ? `-${pre.channel}.${Number(pre.number)}` : `-${pre.channel}`;
  }

  const SIMPLE = /^(\^|~|>=|=)?\s*v?(\d+)(?:\.(\d+|[xX*]))?(?:\.(\d+|[xX*]))?(?:-([0-9A-Za-z.-]+))?$/;

  /** What the dialog starts with: the declared range when it is a simple one, otherwise a caret on `fallback`. */
  function initial(declared: string, fallback: string | null, ecosystem: EcosystemKind): { kind: RangeKind; parts: [string, string, string]; pre: Pre } {
    const text = declared.trim();
    if (text === "*" || text === "" || text === "x" || text === "latest") return { kind: "any", ...split(fallback) };
    const maven = isJvm(ecosystem) ? /^\[\s*(\d+(?:\.\d+)*)\s*,\s*(\d+(?:\.\d+)*)?\s*\)$/.exec(text) : null;
    if (maven) {
      const from = maven[1].split(".");
      const parts: [string, string, string] = [from[0], from[1] ?? "0", from[2] ?? "0"];
      if (from[0] === "0" && !maven[2]) return { kind: "any", ...split(fallback) };
      const upper = maven[2]?.split(".") ?? [];
      const kind: RangeKind = !maven[2] ? "atLeast" : upper.length > 1 && upper[0] === from[0] ? "patch" : "minor";
      return { kind, parts, pre: NO_PRE };
    }
    const m = SIMPLE.exec(text);
    if (m) {
      const num = (s: string | undefined) => (s && /^\d+$/.test(s) ? s : "0");
      const bare: RangeKind = ecosystem === "rust" ? "minor" : "exact";
      // Composer's `~1.2` goes up to below 2.0.
      const tilde: RangeKind = ecosystem === "php" && m[4] === undefined && m[3] !== undefined ? "minor" : "patch";
      const kind: RangeKind = m[1] === "^" ? "minor" : m[1] === "~" ? tilde : m[1] === ">=" ? "atLeast" : m[1] === "=" ? "exact" : bare;
      return { kind, parts: [m[2], num(m[3]), num(m[4])], pre: readPre(m[5]) };
    }
    return { kind: "minor", ...split(fallback) };
  }

  function split(version: string | null | undefined): { parts: [string, string, string]; pre: Pre } {
    const m = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?/.exec(version ?? "");
    return m ? { parts: [m[1], m[2], m[3]], pre: readPre(m[4]) } : { parts: ["", "", ""], pre: NO_PRE };
  }
</script>

<script lang="ts">
  import Dropdown from "uifussel/components/Dropdown.svelte";
  import Modal from "uifussel/components/Modal.svelte";
  import PackageName from "../components/PackageName.svelte";
  import VersionInput from "../components/VersionInput.svelte";
  import type { Package, PackageStatus } from "../lib/api";
  import { explainRange } from "../lib/ranges";

  /** Picks a new range for one package: what kind of updates, and from which version on. */
  let {
    pkg,
    status,
    ecosystem,
    onClose,
  }: { pkg: Package; status: PackageStatus | null; ecosystem: EcosystemKind; onClose: (range: string | null) => void } = $props();

  // Filled once when it opens; the package does not change while it is open.
  const start = () => initial(pkg.declared, pkg.installed ?? status?.latest ?? null, ecosystem);
  let kind = $state<RangeKind>(start().kind);
  let parts = $state<[string, string, string]>(start().parts);
  let pre = $state<Pre>(start().pre);

  const complete = $derived(parts.every((p) => /^\d+$/.test(p)));
  const suffix = $derived(writePre(pre));
  const range = $derived(
    kind === "any" ? writeRange(ecosystem, "any", "") : complete && suffix !== null ? writeRange(ecosystem, kind, `${parts.map(Number).join(".")}${suffix}`) : null,
  );
  const use = (version: string) => ({ parts, pre } = split(version));
  const explained = $derived(range ? explainRange(range, pkg.source, ecosystem) : null);
  const unchanged = $derived(range === pkg.declared.trim());

  /** Versions worth one click: what is installed, the newest in range, the newest of all. */
  const quick = $derived(
    [
      { label: "installed", version: pkg.installed },
      { label: "in range", version: status?.wanted },
      { label: "latest", version: status?.latest },
    ].filter((q, i, all): q is { label: string; version: string } => !!q.version && /^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(q.version) && all.findIndex((o) => o.version === q.version) === i),
  );

  const submit = () => range && !unchanged && onClose(range);
</script>

<Modal title="Change range" onClose={() => onClose(null)}>
  <form class="form range-form" onsubmit={(e) => (e.preventDefault(), submit())}>
    <p class="dialog-text">
      <PackageName name={pkg.name} /> is declared as <code>{pkg.declared}</code>.
    </p>
    <div class="field">
      <span>Updates</span>
      <Dropdown value={kind} options={KINDS} labelOf={(k) => LABELS[k]} onChange={(k) => (kind = k)} label="Updates" />
    </div>
    <div class="field">
      <span>{kind === "atLeast" ? "Lowest version" : kind === "exact" ? "Version" : "From version"}</span>
      <div class="range-version">
        <VersionInput bind:parts disabled={kind === "any"} />
        {#if kind !== "any"}
          {#each quick as q (q.version)}
            <button type="button" class="chip" title="Use {q.version}" onclick={() => use(q.version)}>
              {q.label} <span class="mono">{q.version}</span>
            </button>
          {/each}
        {/if}
      </div>
    </div>
    <div class="field">
      <span>Pre-release</span>
      <div class="range-version">
        <Dropdown value={pre.channel} options={CHANNELS} labelOf={(c) => CHANNEL_LABELS[c]} onChange={(c) => (pre = { ...pre, channel: c })} label="Pre-release" disabled={kind === "any"} />
        {#if kind !== "any" && pre.channel === "other"}
          <input class="pre-input mono" placeholder="next.3" spellcheck="false" autocomplete="off" aria-label="Tag" bind:value={pre.text} />
        {:else if kind !== "any" && pre.channel !== "release"}
          <input class="pre-input mono" inputmode="numeric" placeholder="1" autocomplete="off" aria-label="Number" bind:value={pre.number} />
        {/if}
      </div>
    </div>
    <div class="range-preview" class:empty={!explained}>
      {#if range && explained}
        <code>{range}</code>
        <span><strong>{explained.short}</strong>: {explained.long}</span>
      {:else}
        <span>{suffix === null ? "Fill in the pre-release: letters, digits, dots and dashes." : "Fill in all three parts of the version."}</span>
      {/if}
    </div>
    {#if range && kind !== "any" && suffix}
      <p class="dialog-hint">Pre-releases count only for {parts.map(Number).join(".")}; of later versions only releases are taken.</p>
    {/if}
    <p class="dialog-hint">The package manager then {ecosystem === "rust" ? "locks" : "installs"} what the new range allows.</p>
  </form>
  {#snippet footer()}
    <button onclick={() => onClose(null)}>Cancel</button>
    <button class="primary" disabled={!range || unchanged} title={unchanged ? "That is the current range" : undefined} onclick={submit}>Set range</button>
  {/snippet}
</Modal>
