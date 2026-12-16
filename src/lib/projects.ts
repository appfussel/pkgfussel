import type { EcosystemInfo } from "./api";

/** `/home/me/projects/x` → `~/projects/x`. */
export const shortPath = (path: string) => path.replace(/^(\/home\/[^/]+|\/Users\/[^/]+|[A-Z]:\\Users\\[^\\]+)/, "~");

/** `pnpm 9.15.0`, or just `pnpm` when the project does not pin a version. */
export const managerLabel = (info: EcosystemInfo) => (info.packageManagerVersion ? `${info.packageManager} ${info.packageManagerVersion}` : info.packageManager);
