import type { Advisory, AuditReport, DependencyGraph, DependencyRoot, Package, Severity } from "./api";
import { packageKey } from "./project.svelte";

/** `start` and everything it depends on, directly or not. */
export function closure(graph: DependencyGraph, start: number): Set<number> {
  const seen = new Set([start]);
  const todo = [start];
  while (todo.length) {
    for (const j of graph.nodes[todo.pop()!].deps) {
      if (!seen.has(j)) {
        seen.add(j);
        todo.push(j);
      }
    }
  }
  return seen;
}

/** What a dependency of the workspace brings along. */
export interface PullsIn {
  /** Installed packages it needs, itself not counted. */
  total: number;
  /** Of those, the ones no other dependency of the workspace needs. */
  only: number;
}

/** By package key: how many more packages each dependency of the workspace brings in. */
export function pullsIn(graph: DependencyGraph, overrides: Package[] = []): Map<string, PullsIn> {
  const direct = new Set(graph.roots.flatMap((r) => (r.node === null ? [] : [r.node])));
  const closures = graph.roots.map((r) => (r.node === null ? null : closure(graph, r.node)));
  const owners = new Map<number, number>();
  for (const c of closures) for (const j of c ?? []) if (!direct.has(j)) owners.set(j, (owners.get(j) ?? 0) + 1);
  const out = new Map<string, PullsIn>();
  graph.roots.forEach((r, i) => {
    const c = closures[i];
    if (!c) return;
    let only = 0;
    for (const j of c) if (j !== r.node && owners.get(j) === 1) only++;
    out.set(packageKey(r), { total: c.size - 1, only });
  });
  // An override is no dependency itself: it counts what the package it sets brings in.
  for (const p of overrides) {
    const node = graph.nodes.findIndex((n) => n.name === p.name && n.version === p.installed);
    if (node < 0) continue;
    const c = closure(graph, node);
    let only = 0;
    for (const j of c) if (j !== node && owners.get(j) === 1) only++;
    out.set(packageKey(p), { total: c.size - 1, only });
  }
  return out;
}

/** The shortest way from `from` to `to`, both included, or null. */
export function path(graph: DependencyGraph, from: number, to: number): number[] | null {
  const came = new Map<number, number>([[from, -1]]);
  const todo = [from];
  for (let k = 0; k < todo.length; k++) {
    const i = todo[k];
    if (i === to) {
      const out = [to];
      for (let at = came.get(to)!; at !== -1; at = came.get(at)!) out.push(at);
      return out.reverse();
    }
    for (const j of graph.nodes[i].deps) {
      if (!came.has(j)) {
        came.set(j, i);
        todo.push(j);
      }
    }
  }
  return null;
}

export const SEVERITIES: Severity[] = ["critical", "high", "moderate", "low", "info"];
export const SEVERITY_LABELS: Record<Severity, string> = { critical: "Critical", high: "High", moderate: "Moderate", low: "Low", info: "Info" };
const RANK: Record<Severity, number> = { info: 0, low: 1, moderate: 2, high: 3, critical: 4 };

export const worst = (advisories: Advisory[]): Severity =>
  advisories.reduce<Severity>((w, a) => (RANK[a.severity] > RANK[w] ? a.severity : w), "info");

export const worse = (a: Severity, b: Severity) => RANK[a] - RANK[b];

/** A vulnerable installed package, and which dependencies of the workspace bring it in and how. */
export interface Vulnerable {
  node: number;
  name: string;
  version: string;
  advisories: Advisory[];
  severity: Severity;
  /** The first newer release that none of the advisories affects. */
  fix: string | null;
  /** The dependencies of the workspace that lead to it, each with the shortest way as names. */
  via: { root: DependencyRoot; path: string[] }[];
  /** It is itself a dependency of the workspace. */
  direct: boolean;
}

export function vulnerabilities(report: AuditReport): Vulnerable[] {
  const { graph } = report;
  return report.findings
    .map((f) => {
      const node = graph.nodes[f.node];
      const via = graph.roots.flatMap((root) => {
        const way = root.node === null ? null : path(graph, root.node, f.node);
        return way ? [{ root, path: way.map((i) => graph.nodes[i].name) }] : [];
      });
      const advisories = [...f.advisories].sort((a, b) => worse(b.severity, a.severity));
      return {
        node: f.node,
        name: node.name,
        version: node.version ?? "",
        advisories,
        severity: worst(advisories),
        fix: f.fix,
        via,
        direct: graph.roots.some((r) => r.node === f.node),
      };
    })
    .sort((a, b) => worse(b.severity, a.severity) || a.name.localeCompare(b.name));
}

/** What makes a dependency of the workspace vulnerable. */
export interface Exposure {
  severity: Severity;
  /** Advisories in all. */
  count: number;
  /** The vulnerable packages, worst first; `self` when it is the dependency itself. */
  culprits: { name: string; version: string; severity: Severity; self: boolean }[];
}

/** By package key: what makes each dependency of the workspace vulnerable. */
export function exposure(found: Vulnerable[], overrides: Package[] = []): Map<string, Exposure> {
  const out = new Map<string, Exposure>();
  // `found` is sorted worst first, so the first culprit sets the severity.
  for (const v of found) {
    for (const { root, path } of v.via) {
      const key = packageKey(root);
      const e = out.get(key) ?? { severity: v.severity, count: 0, culprits: [] };
      e.count += v.advisories.length;
      if (!e.culprits.some((c) => c.name === v.name && c.version === v.version)) {
        e.culprits.push({ name: v.name, version: v.version, severity: v.severity, self: path.length === 1 });
      }
      out.set(key, e);
    }
    // An override is exposed through the package it sets: that one itself, or what it brings in.
    for (const p of overrides) {
      const self = v.name === p.name && v.version === p.installed;
      if (!self && !v.via.some((w) => w.path.slice(0, -1).includes(p.name))) continue;
      const key = packageKey(p);
      const e = out.get(key) ?? { severity: v.severity, count: 0, culprits: [] };
      e.count += v.advisories.length;
      if (!e.culprits.some((c) => c.name === v.name && c.version === v.version)) {
        e.culprits.push({ name: v.name, version: v.version, severity: v.severity, self });
      }
      out.set(key, e);
    }
  }
  return out;
}
