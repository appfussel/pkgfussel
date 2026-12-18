import type { EcosystemInfo, EcosystemKind } from "./api";

/** Java and Kotlin: JVM builds, handled the same way. */
export const isJvm = (kind: EcosystemKind) => kind === "java" || kind === "kotlin";

/** `/home/me/projects/x` → `~/projects/x`. */
export const shortPath = (path: string) => path.replace(/^(\/home\/[^/]+|\/Users\/[^/]+|[A-Z]:\\Users\\[^\\]+)/, "~");

/** `pnpm 9.15.0`, or just `pnpm` when the project does not pin a version. */
export const managerLabel = (info: EcosystemInfo) => (info.packageManagerVersion ? `${info.packageManager} ${info.packageManagerVersion}` : info.packageManager);
