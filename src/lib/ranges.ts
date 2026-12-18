import type { EcosystemKind, Source } from "./api";
import { isJvm } from "./projects";

/** What a declared range lets the package manager install: a few words, and the exact bounds. */
export type RangeExplanation = { short: string; long: string };

/** How a range is labelled in a list: a word or two, the same for ranges that behave alike. */
export type RangeTag = { label: string; kind: "minor" | "patch" | "exact" | "open" | "source" | "other" };

type Partial = { major: number | null; minor: number | null; patch: number | null; pre: string };

const PARTIAL = /^v?(\d+|[xX*])(?:\.(\d+|[xX*]))?(?:\.(\d+|[xX*]))?(-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const COMPARATOR = /^(>=|<=|>|<|=)?\s*(.+)$/;

/** `1.2.x` and the like; a wildcard makes every part after it a wildcard too. */
function parse(text: string): Partial | null {
  const m = PARTIAL.exec(text.trim());
  if (!m) return null;
  const num = (s: string | undefined) => (s === undefined || /^[xX*]$/.test(s) ? null : Number(s));
  const major = num(m[1]);
  const minor = major === null ? null : num(m[2]);
  const patch = minor === null ? null : num(m[3]);
  return { major, minor, patch, pre: m[4] ?? "" };
}

const lowest = (p: Partial) => `${p.major ?? 0}.${p.minor ?? 0}.${p.patch ?? 0}${p.pre}`;
const full = (p: Partial) => p.major !== null && p.minor !== null && p.patch !== null;

const EXACT = "exact version, no updates";
const PATCH = "patch updates only";
const MINOR = "minor and patch updates";
const ANY = "any version";

const between = (short: string, from: string, below: string): RangeExplanation => ({ short, long: `from ${from} up to below ${below}` });

/** `^`: everything up to the next change of the first part that is not zero. */
function caret(p: Partial): RangeExplanation {
  const from = lowest(p);
  if (p.major === null) return { short: ANY, long: "every version" };
  if (p.major > 0) return between(MINOR, from, `${p.major + 1}.0.0`);
  if (p.minor === null) return between(MINOR, from, "1.0.0");
  if (p.minor > 0) return between(PATCH, from, `0.${p.minor + 1}.0`);
  if (p.patch === null) return between(PATCH, from, "0.1.0");
  return { short: EXACT, long: `only ${from}: below 0.1.0 a caret allows no updates` };
}

/** `~`: patch updates, or minor ones when only the major version is given. */
function tilde(p: Partial): RangeExplanation {
  const from = lowest(p);
  if (p.major === null) return { short: ANY, long: "every version" };
  if (p.minor === null) return between(MINOR, from, `${p.major + 1}.0.0`);
  return between(PATCH, from, `${p.major}.${p.minor + 1}.0`);
}

/** A version without an operator: exact when complete, otherwise the missing parts are free. */
function bare(p: Partial): RangeExplanation {
  if (full(p)) return { short: EXACT, long: `only ${lowest(p)}` };
  if (p.major === null) return { short: ANY, long: "every version" };
  if (p.minor === null) return between(MINOR, lowest(p), `${p.major + 1}.0.0`);
  return between(PATCH, lowest(p), `${p.major}.${p.minor + 1}.0`);
}

/** One range without `||`. */
function explainOne(text: string): RangeExplanation | null {
  const range = text.trim();
  if (range === "" || range === "*" || /^[xX]$/.test(range)) return { short: ANY, long: "every version" };

  const hyphen = /^(\S+)\s+-\s+(\S+)$/.exec(range);
  if (hyphen) {
    const [a, b] = [parse(hyphen[1]), parse(hyphen[2])];
    if (!a || !b) return null;
    return { short: `${lowest(a)} to ${hyphen[2]}`, long: `from ${lowest(a)} up to and including ${hyphen[2]}` };
  }

  const comparators = range.split(/\s+/);
  if (comparators.length === 1) {
    const op = range[0];
    const p = parse(range.replace(/^[\^~]/, "").replace(/^>=|^<=|^[<>=]/, "").trim());
    if (op === "^" && p) return caret(p);
    if (op === "~" && p) return tilde(p);
  }

  // Shown as written: `>1` means after every 1.x, which a filled in `1.0.0` would hide.
  const parts = comparators.map((c) => COMPARATOR.exec(c)).map((m) => (m ? { op: m[1] ?? "", version: parse(m[2]), text: m[2] } : null));
  if (parts.some((p) => !p?.version)) return null;
  const valid = parts as { op: string; version: Partial; text: string }[];
  if (valid.length === 1) {
    const { op, version, text: v } = valid[0];
    switch (op) {
      case ">=":
        return { short: `${v} or newer, majors too`, long: `${v} and every newer version, also new major versions` };
      case ">":
        return { short: `newer than ${v}, majors too`, long: `every version after ${v}, also new major versions` };
      case "<":
        return { short: `older than ${v}`, long: `every version before ${v}` };
      case "<=":
        return { short: `${v} or older`, long: `${v} and every older version` };
      default:
        return bare(version);
    }
  }
  if (valid.length === 2) {
    const lower = valid.find((p) => p.op.startsWith(">"));
    const upper = valid.find((p) => p.op.startsWith("<"));
    if (lower && upper) {
      const from = lower.op === ">" ? `after ${lower.text}` : `from ${lower.text}`;
      const to = upper.op === "<" ? `up to below ${upper.text}` : `up to and including ${upper.text}`;
      return { short: `${lower.text} to ${upper.op === "<" ? "below " : ""}${upper.text}`, long: `${from} ${to}` };
    }
  }
  return { short: "custom range", long: range };
}

/** Explains `declared`, the range or specifier as written in the manifest. */
/** A Cargo requirement in npm's words: a bare version is a caret one, commas join like spaces. */
const fromCargo = (req: string) =>
  req
    .split(",")
    .map((r) => r.trim())
    .map((r) => (/^\d/.test(r) ? `^${r}` : r))
    .join(" ");

/**
 * A Composer constraint in npm's words: `|` is `||`, commas join like spaces, `~1.2` goes up to
 * below 2.0, a fourth part and stability flags like `@dev` count for nothing here.
 */
function fromComposer(constraint: string): string {
  const one = (word: string) => {
    const m = /^(\^|~|>=|<=|>|<|==?|!=|<>)?v?(\d+(?:\.(?:\d+|[xX*])){0,3})(-[0-9A-Za-z.]+)?$/.exec(word.split("@")[0]);
    if (!m) return word.split("@")[0] || "*";
    const op = m[1] === "==" ? "=" : m[1] ?? "";
    const parts = m[2].split(".").slice(0, 3);
    const pre = m[3] ? `-${m[3].slice(1).toLowerCase()}` : "";
    if (op === "~" && parts.length === 2 && /^\d+$/.test(parts[1])) {
      return parts[0] === "0" ? `>=0.${parts[1]}.0${pre} <1.0.0` : `^${parts.join(".")}${pre}`;
    }
    return `${op}${parts.join(".")}${pre}`;
  };
  return constraint
    .split(/\|\|?/)
    .map((alternative) =>
      alternative
        .replace(/(>=|<=|!=|<>|==|>|<|=|\^|~)\s+/g, "$1")
        .split(/[\s,]+/)
        .filter(Boolean)
        .map((w) => (w === "-" ? w : one(w)))
        .join(" "),
    )
    .join(" || ");
}

/**
 * A Maven version or range in npm's words: a plain version is the one Maven takes, `[1.0,2.0)`
 * is `>=1.0.0 <2.0.0`; qualifiers like `.RELEASE` or `-jre` count for nothing here.
 */
function fromMaven(spec: string): string {
  const norm = (v: string) => {
    const parts = (/^\d+(?:\.\d+){0,2}/.exec(v.trim())?.[0] ?? "0").split(".");
    while (parts.length < 3) parts.push("0");
    return parts.join(".");
  };
  // Gradle: `1.2.+` takes any 1.2.x, `+` anything, `1.0!!` strictly 1.0.
  const s = spec.trim().replace(/!!$/, "");
  if (s === "+" || s.startsWith("latest.")) return "*";
  if (s.endsWith(".+")) return `${s.slice(0, -2)}.x`;
  if (!/^[[(]/.test(s)) return /^\d/.test(s) ? norm(s) : s;
  return [...s.matchAll(/([[(])([^\])]*)([\])])/g)]
    .map(([, open, inner, close]) => {
      if (!inner.includes(",")) return norm(inner);
      const [low, high] = inner.split(",").map((x) => x.trim());
      const lower = low ? `${open === "[" ? ">=" : ">"}${norm(low)}` : "";
      const upper = high ? `${close === "]" ? "<=" : "<"}${norm(high)}` : "";
      return [lower, upper].filter(Boolean).join(" ") || "*";
    })
    .join(" || ");
}

export function explainRange(declared: string, source: Source, kind: EcosystemKind = "node"): RangeExplanation {
  if (source.type === "override") {
    if (kind === "rust") return { short: "patch", long: `${source.target} puts this in place of the published crate everywhere: ${declared.trim()}` };
    // The value of an override reads like any range.
    source = { type: "registry", name: "", range: declared.trim() };
  }
  if (source.type === "platform") {
    const what = declared.trim() || "*";
    return { short: "platform requirement", long: `PHP or one of its extensions must match ${what}; Composer checks it, but never installs it` };
  }
  if (kind === "php" && source.type === "registry") source = { ...source, range: fromComposer(source.range) };
  if (kind === "rust" && source.type === "url") {
    return { short: "another registry", long: `from the registry named in Cargo.toml, not from crates.io: ${declared}` };
  }
  if (kind === "rust" && source.type === "registry") source = { ...source, range: fromCargo(source.range) };
  if (isJvm(kind) && source.type === "catalog") {
    if (source.catalog.endsWith(".toml")) return { short: "version from the catalog", long: `${declared || "the version"} is set in gradle/${source.catalog}` };
    if (source.catalog === "the Kotlin plugin") return { short: "Kotlin's version", long: `${declared} is the version of the Kotlin plugin, which Kotlin's own libraries follow` };
    return source.catalog
      ? { short: "managed version", long: `${declared || "the version"} comes from the dependency management of ${source.catalog}` }
      : { short: "managed version", long: "no version here and none found in a parent, BOM or platform on disk" };
  }
  if (isJvm(kind) && source.type === "registry") source = { ...source, range: fromMaven(source.range) };
  switch (source.type) {
    case "workspace":
      return { short: "workspace of this project", long: "linked to the workspace of the same name in this project, never from the registry" };
    case "catalog":
      return { short: "version from the catalog", long: `the range is set in the ${source.catalog || "default"} catalog of pnpm-workspace.yaml` };
    case "local":
      return { short: "local folder or file", long: `taken from ${declared} on disk, never updated from the registry` };
    case "git":
      return { short: "git repository", long: "installed from a git repository; updates come from the branch, tag or commit it names" };
    case "url":
      return { short: "tarball from a URL", long: "always the tarball at this address" };
  }
  // An alias: `npm:name@range` explains like its range.
  const range = source.range;
  const alternatives = range.split("||").map((r) => r.trim());
  if (alternatives.length > 1) {
    const each = alternatives.map(explainOne);
    if (each.every(Boolean)) {
      const known = each as RangeExplanation[];
      const same = known.every((e) => e.short === known[0].short);
      return { short: same ? known[0].short : `one of ${alternatives.length} ranges`, long: known.map((e, i) => `${alternatives[i]}: ${e.long}`).join("; or ") };
    }
  }
  const explained = explainOne(range);
  if (explained) return explained;
  // Not a range: a dist-tag like `latest` or `next`.
  if (/^[A-Za-z][\w.-]*$/.test(range)) {
    return { short: `follows the "${range}" tag`, long: `whatever version the registry's "${range}" tag points to at install time` };
  }
  return { short: "custom range", long: range };
}

/** The label of `e` for a list, where the full sentence would repeat on every row. */
export function rangeTag(e: RangeExplanation): RangeTag {
  switch (e.short) {
    case MINOR:
      return { label: "minor + patch", kind: "minor" };
    case PATCH:
      return { label: "patch only", kind: "patch" };
    case EXACT:
      return { label: "exact", kind: "exact" };
    case ANY:
      return { label: "any", kind: "open" };
  }
  if (e.short.includes("majors too")) return { label: "no upper limit", kind: "open" };
  if (e.short.startsWith("older than") || e.short.endsWith("or older")) return { label: "upper limit", kind: "other" };
  if (e.short.startsWith("follows")) return { label: "tag", kind: "other" };
  if (e.short.startsWith("one of")) return { label: "several ranges", kind: "other" };
  if (/ to /.test(e.short)) return { label: "between", kind: "other" };
  if (e.short === "patch") return { label: e.short, kind: "source" };
  const first = e.short.split(" ")[0];
  const source = SOURCE_LABELS[first];
  return source ? { label: source, kind: "source" } : { label: "custom", kind: "other" };
}

/** Not a range but where the package comes from, by the first word of the explanation. */
const SOURCE_LABELS: Record<string, string> = {
  workspace: "workspace",
  version: "catalog",
  managed: "managed",
  local: "local",
  git: "git",
  tarball: "url",
  another: "other registry",
};
