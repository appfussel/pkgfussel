import type { Package, UpdateKind } from "./api";

export const UPDATE_LABELS: Record<UpdateKind, string> = { none: "", prerelease: "pre", patch: "patch", minor: "minor", major: "major" };

/** The name to ask the registry for: an alias points at another package. */
export const registryName = (p: Package): string | null => {
  switch (p.source.type) {
    case "registry":
      return p.source.name;
    case "catalog":
      return p.name;
    case "override":
      // Cargo's patches point at a folder or repository, not at a published version.
      return p.source.target.startsWith("[") ? null : p.name;
    default:
      return null;
  }
};
