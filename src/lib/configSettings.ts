import type { ConfigEntry, PackageManager } from "./api";

export type Choice = { value: string; label: string };

export type SettingKind =
  | { type: "bool" }
  | { type: "text"; placeholder?: string }
  | { type: "number"; placeholder?: string }
  | { type: "secret" }
  | { type: "list"; placeholder?: string }
  | { type: "choice"; options: Choice[] };

/** A setting the settings form knows: what it is called and does, and how it is picked. */
export type Setting = {
  key: string[];
  label: string;
  about: string;
  group: string;
  kind: SettingKind;
  /** What applies while it is not set, in words. */
  fallback?: string;
  /** The package managers that read it from this file; all of them when missing. */
  only?: PackageManager[];
};

const bool = { type: "bool" } as const;
const PREFIXES: Choice[] = [
  { value: "^", label: "^ minor and patch updates" },
  { value: "~", label: "~ patch updates only" },
];

const NPMRC: Setting[] = [
  {
    key: ["registry"],
    label: "Registry",
    about: "Where packages come from.",
    group: "Registry",
    kind: { type: "text", placeholder: "https://registry.npmjs.org/" },
    fallback: "npmjs.org",
  },
  {
    key: ["save-exact"],
    label: "Save exact versions",
    about: "New packages get an exact version instead of a range.",
    group: "Adding packages",
    kind: bool,
    fallback: "no",
    only: ["npm", "pnpm"],
  },
  {
    key: ["save-prefix"],
    label: "Range for new packages",
    about: "The kind of range new packages get.",
    group: "Adding packages",
    kind: { type: "choice", options: PREFIXES },
    fallback: "^",
    only: ["npm", "pnpm"],
  },
  {
    key: ["engine-strict"],
    label: "Check Node version",
    about: "Refuse packages whose engines field does not allow your Node version.",
    group: "Installing",
    kind: bool,
    fallback: "no",
    only: ["npm", "pnpm"],
  },
  {
    key: ["ignore-scripts"],
    label: "Skip install scripts",
    about: "Packages run no scripts while they are installed. Safer, but some packages then do not work.",
    group: "Installing",
    kind: bool,
    fallback: "no",
    only: ["npm", "pnpm", "yarn"],
  },
  {
    key: ["legacy-peer-deps"],
    label: "Ignore peer dependencies",
    about: "Install as npm 6 did: peer dependencies are neither installed nor checked.",
    group: "Installing",
    kind: bool,
    fallback: "no",
    only: ["npm"],
  },
  {
    key: ["prefer-offline"],
    label: "Prefer the cache",
    about: "Take packages from the local cache when it has them, and ask the registry less.",
    group: "Installing",
    kind: bool,
    fallback: "no",
    only: ["npm", "pnpm"],
  },
  {
    key: ["package-lock"],
    label: "Write package-lock.json",
    about: "Record the installed versions in a lockfile.",
    group: "Installing",
    kind: bool,
    fallback: "yes",
    only: ["npm"],
  },
  { key: ["audit"], label: "Audit on install", about: "Look for known vulnerabilities after each install.", group: "Installing", kind: bool, fallback: "yes", only: ["npm"] },
  { key: ["fund"], label: "Funding notes", about: "Tell after an install which packages ask for funding.", group: "Installing", kind: bool, fallback: "yes", only: ["npm"] },
  {
    key: ["node-linker"],
    label: "node_modules layout",
    about: "How pnpm lays out node_modules.",
    group: "pnpm",
    kind: {
      type: "choice",
      options: [
        { value: "isolated", label: "isolated: symlinks, strict" },
        { value: "hoisted", label: "hoisted: flat, like npm" },
        { value: "pnp", label: "pnp: no node_modules" },
      ],
    },
    fallback: "isolated",
    only: ["pnpm"],
  },
  {
    key: ["auto-install-peers"],
    label: "Install peer dependencies",
    about: "Missing peer dependencies are installed automatically.",
    group: "pnpm",
    kind: bool,
    fallback: "yes",
    only: ["pnpm"],
  },
  {
    key: ["strict-peer-dependencies"],
    label: "Fail on peer conflicts",
    about: "An install stops when a peer dependency is missing or does not fit.",
    group: "pnpm",
    kind: bool,
    fallback: "no",
    only: ["pnpm"],
  },
  {
    key: ["shamefully-hoist"],
    label: "Hoist everything",
    about: "Make all packages reachable from the root, for tools that expect a flat node_modules.",
    group: "pnpm",
    kind: bool,
    fallback: "no",
    only: ["pnpm"],
  },
];

const PNPM_WORKSPACE: Setting[] = [
  {
    key: ["packages"],
    label: "Workspace folders",
    about: "The folders that hold the packages of the workspace, as globs.",
    group: "Workspace",
    kind: { type: "list", placeholder: "packages/*" },
  },
  {
    key: ["linkWorkspacePackages"],
    label: "Link workspace packages",
    about: "A dependency on a package of the workspace links to it instead of coming from the registry.",
    group: "Workspace",
    kind: bool,
    fallback: "no",
  },
  {
    key: ["onlyBuiltDependencies"],
    label: "Allowed install scripts",
    about: "Packages that may run scripts while they are installed. Since pnpm 10 all others may not.",
    group: "Installing",
    kind: { type: "list", placeholder: "esbuild" },
  },
  {
    key: ["nodeLinker"],
    label: "node_modules layout",
    about: "How pnpm lays out node_modules.",
    group: "Installing",
    kind: {
      type: "choice",
      options: [
        { value: "isolated", label: "isolated: symlinks, strict" },
        { value: "hoisted", label: "hoisted: flat, like npm" },
        { value: "pnp", label: "pnp: no node_modules" },
      ],
    },
    fallback: "isolated",
  },
  {
    key: ["autoInstallPeers"],
    label: "Install peer dependencies",
    about: "Missing peer dependencies are installed automatically.",
    group: "Installing",
    kind: bool,
    fallback: "yes",
  },
  {
    key: ["strictPeerDependencies"],
    label: "Fail on peer conflicts",
    about: "An install stops when a peer dependency is missing or does not fit.",
    group: "Installing",
    kind: bool,
    fallback: "no",
  },
  {
    key: ["shamefullyHoist"],
    label: "Hoist everything",
    about: "Make all packages reachable from the root, for tools that expect a flat node_modules.",
    group: "Installing",
    kind: bool,
    fallback: "no",
  },
  {
    key: ["savePrefix"],
    label: "Range for new packages",
    about: "The kind of range new packages get.",
    group: "Adding packages",
    kind: { type: "choice", options: PREFIXES },
    fallback: "^",
  },
];

const YARNRC_YML: Setting[] = [
  {
    key: ["npmRegistryServer"],
    label: "Registry",
    about: "Where packages come from.",
    group: "Registry",
    kind: { type: "text", placeholder: "https://registry.yarnpkg.com" },
    fallback: "registry.yarnpkg.com",
  },
  {
    key: ["npmAuthToken"],
    label: "Login token",
    about: "Sent to the registry. Better read from an environment variable, e.g. ${NPM_TOKEN}.",
    group: "Registry",
    kind: { type: "secret" },
  },
  {
    key: ["defaultSemverRangePrefix"],
    label: "Range for new packages",
    about: "The kind of range new packages get.",
    group: "Adding packages",
    kind: { type: "choice", options: [...PREFIXES, { value: "", label: "exact version" }] },
    fallback: "^",
  },
  {
    key: ["nodeLinker"],
    label: "Install as",
    about: "How yarn puts the packages on disk.",
    group: "Installing",
    kind: {
      type: "choice",
      options: [
        { value: "pnp", label: "pnp: no node_modules" },
        { value: "node-modules", label: "node-modules: like npm" },
        { value: "pnpm", label: "pnpm: symlinks, like pnpm" },
      ],
    },
    fallback: "pnp",
  },
  {
    key: ["enableScripts"],
    label: "Run install scripts",
    about: "Packages may run scripts while they are installed.",
    group: "Installing",
    kind: bool,
    fallback: "yes",
  },
  {
    key: ["enableImmutableInstalls"],
    label: "Keep the lockfile as it is",
    about: "An install fails instead of changing yarn.lock. Usually on in CI.",
    group: "Installing",
    kind: bool,
    fallback: "yes in CI, else no",
  },
  {
    key: ["enableGlobalCache"],
    label: "Shared cache",
    about: "Keep downloaded packages in one cache for all projects instead of .yarn/cache.",
    group: "Installing",
    kind: bool,
    fallback: "yes",
  },
  { key: ["enableTelemetry"], label: "Telemetry", about: "Send anonymous usage data to the yarn team.", group: "Other", kind: bool, fallback: "yes" },
  {
    key: ["yarnPath"],
    label: "Yarn release",
    about: "A yarn release file in the project that runs instead of the installed yarn.",
    group: "Other",
    kind: { type: "text", placeholder: ".yarn/releases/yarn-4.5.0.cjs" },
  },
];

const YARNRC: Setting[] = [
  {
    key: ["registry"],
    label: "Registry",
    about: "Where packages come from.",
    group: "Registry",
    kind: { type: "text", placeholder: "https://registry.yarnpkg.com" },
    fallback: "registry.yarnpkg.com",
  },
  {
    key: ["save-prefix"],
    label: "Range for new packages",
    about: "The kind of range new packages get.",
    group: "Adding packages",
    kind: { type: "choice", options: PREFIXES },
    fallback: "^",
  },
  {
    key: ["ignore-scripts"],
    label: "Skip install scripts",
    about: "Packages run no scripts while they are installed. Safer, but some packages then do not work.",
    group: "Installing",
    kind: bool,
    fallback: "no",
  },
  {
    key: ["network-timeout"],
    label: "Network timeout",
    about: "Milliseconds to wait for the registry before giving up.",
    group: "Installing",
    kind: { type: "number", placeholder: "30000" },
    fallback: "30000",
  },
  {
    key: ["yarn-offline-mirror"],
    label: "Offline mirror",
    about: "A folder that keeps every downloaded package, so installs work without network.",
    group: "Offline",
    kind: { type: "text", placeholder: "./npm-packages-offline-cache" },
  },
  {
    key: ["yarn-offline-mirror-pruning"],
    label: "Prune the mirror",
    about: "Delete packages from the mirror that the lockfile no longer needs.",
    group: "Offline",
    kind: bool,
    fallback: "no",
  },
];

const BUNFIG: Setting[] = [
  {
    key: ["install", "registry"],
    label: "Registry",
    about: "Where packages come from.",
    group: "Registry",
    kind: { type: "text", placeholder: "https://registry.npmjs.org/" },
    fallback: "npmjs.org",
  },
  {
    key: ["install", "exact"],
    label: "Save exact versions",
    about: "New packages get an exact version instead of a range.",
    group: "Adding packages",
    kind: bool,
    fallback: "no",
  },
  {
    key: ["install", "linker"],
    label: "node_modules layout",
    about: "How bun lays out node_modules.",
    group: "Installing",
    kind: {
      type: "choice",
      options: [
        { value: "hoisted", label: "hoisted: flat, like npm" },
        { value: "isolated", label: "isolated: symlinks, like pnpm" },
      ],
    },
    fallback: "hoisted, isolated in new workspaces",
  },
  { key: ["install", "dev"], label: "Dev dependencies", about: "Install devDependencies.", group: "Installing", kind: bool, fallback: "yes" },
  { key: ["install", "optional"], label: "Optional dependencies", about: "Install optionalDependencies.", group: "Installing", kind: bool, fallback: "yes" },
  { key: ["install", "peer"], label: "Peer dependencies", about: "Install peerDependencies.", group: "Installing", kind: bool, fallback: "yes" },
  {
    key: ["install", "production"],
    label: "Production only",
    about: "Leave out devDependencies, as for a deployment.",
    group: "Installing",
    kind: bool,
    fallback: "no",
  },
  {
    key: ["install", "frozenLockfile"],
    label: "Keep the lockfile as it is",
    about: "An install fails instead of changing the lockfile.",
    group: "Installing",
    kind: bool,
    fallback: "no",
  },
  {
    key: ["install", "saveTextLockfile"],
    label: "Text lockfile",
    about: "Write bun.lock as text instead of the binary bun.lockb.",
    group: "Installing",
    kind: bool,
    fallback: "yes since bun 1.2",
  },
];

const CARGO_CONFIG: Setting[] = [
  {
    key: ["net", "offline"],
    label: "Offline",
    about: "Cargo uses only what it has downloaded already.",
    group: "Network",
    kind: bool,
    fallback: "no",
  },
  {
    key: ["net", "git-fetch-with-cli"],
    label: "Fetch with the git command",
    about: "Uses the installed git for git dependencies and indexes, with its logins and proxy settings.",
    group: "Network",
    kind: bool,
    fallback: "no, Cargo's own git",
  },
  {
    key: ["registries", "crates-io", "protocol"],
    label: "crates.io protocol",
    about: "How Cargo reads the crates.io index.",
    group: "Network",
    kind: {
      type: "choice",
      options: [
        { value: "sparse", label: "sparse: only what is needed, over HTTP" },
        { value: "git", label: "git: the whole index as a repository" },
      ],
    },
    fallback: "sparse",
  },
  {
    key: ["build", "target"],
    label: "Target",
    about: "The platform builds are for, e.g. wasm32-unknown-unknown.",
    group: "Building",
    kind: { type: "text", placeholder: "x86_64-unknown-linux-gnu" },
    fallback: "this computer's",
  },
  {
    key: ["build", "target-dir"],
    label: "Target folder",
    about: "Where build output goes.",
    group: "Building",
    kind: { type: "text", placeholder: "target" },
    fallback: "target",
  },
  {
    key: ["build", "jobs"],
    label: "Parallel jobs",
    about: "How many compiler jobs run at once.",
    group: "Building",
    kind: { type: "number", placeholder: "8" },
    fallback: "one per CPU",
  },
  {
    key: ["build", "rustflags"],
    label: "Compiler flags",
    about: "Extra flags for every rustc call.",
    group: "Building",
    kind: { type: "list", placeholder: "-C target-cpu=native" },
  },
  {
    key: ["resolver", "incompatible-rust-versions"],
    label: "Newer crates than the Rust version allows",
    about: "Whether resolving picks crate versions that need a newer Rust than rust-version says.",
    group: "Resolving",
    kind: {
      type: "choice",
      options: [
        { value: "fallback", label: "fallback: prefer ones that fit" },
        { value: "allow", label: "allow: newest, whatever they need" },
      ],
    },
    fallback: "fallback with resolver 3, allow before",
  },
];

const RUST_TOOLCHAIN: Setting[] = [
  {
    key: ["toolchain", "channel"],
    label: "Channel",
    about: "The Rust version the project builds with: stable, beta, nightly or a version like 1.85.0.",
    group: "Toolchain",
    kind: { type: "text", placeholder: "stable" },
    fallback: "rustup's default",
  },
  {
    key: ["toolchain", "components"],
    label: "Components",
    about: "Extra parts rustup installs with it.",
    group: "Toolchain",
    kind: { type: "list", placeholder: "clippy" },
  },
  {
    key: ["toolchain", "targets"],
    label: "Targets",
    about: "Platforms to install the standard library for.",
    group: "Toolchain",
    kind: { type: "list", placeholder: "wasm32-unknown-unknown" },
  },
  {
    key: ["toolchain", "profile"],
    label: "Profile",
    about: "Which set of components a new toolchain comes with.",
    group: "Toolchain",
    kind: {
      type: "choice",
      options: [
        { value: "minimal", label: "minimal: compiler, std and cargo" },
        { value: "default", label: "default: also clippy, rustfmt and docs" },
        { value: "complete", label: "complete: everything" },
      ],
    },
    fallback: "rustup's profile",
  },
];

const COMPOSER_CONFIG: Setting[] = [
  {
    key: ["sort-packages"],
    label: "Sort packages",
    about: "Keeps require and require-dev in alphabetical order when packages are added.",
    group: "Installing",
    kind: bool,
    fallback: "off",
  },
  {
    key: ["preferred-install"],
    label: "Install from",
    about: "Whether packages come as archives or as clones of their repository.",
    group: "Installing",
    kind: {
      type: "choice",
      options: [
        { value: "dist", label: "dist: archives, faster" },
        { value: "source", label: "source: repository clones" },
        { value: "auto", label: "auto: clones for dev versions" },
      ],
    },
    fallback: "dist",
  },
  {
    key: ["process-timeout"],
    label: "Process timeout",
    about: "Seconds a command like a git clone or a script may take.",
    group: "Installing",
    kind: { type: "number", placeholder: "300" },
    fallback: "300",
  },
  {
    key: ["lock"],
    label: "Write composer.lock",
    about: "Whether installing writes the lockfile.",
    group: "Installing",
    kind: bool,
    fallback: "on",
  },
  {
    key: ["bump-after-update"],
    label: "Bump constraints after updates",
    about: "Raises the lower end of each constraint to the version an update installed.",
    group: "Installing",
    kind: {
      type: "choice",
      options: [
        { value: "true", label: "all packages" },
        { value: "dev", label: "only require-dev" },
        { value: "no-dev", label: "only require" },
        { value: "false", label: "off" },
      ],
    },
    fallback: "off",
  },
  {
    key: ["platform-check"],
    label: "Platform check",
    about: "What the autoloader checks at runtime: the PHP version, its extensions too, or nothing.",
    group: "Platform",
    kind: {
      type: "choice",
      options: [
        { value: "php-only", label: "PHP version only" },
        { value: "true", label: "PHP and its extensions" },
        { value: "false", label: "nothing" },
      ],
    },
    fallback: "PHP version only",
  },
  {
    key: ["optimize-autoloader"],
    label: "Optimize the autoloader",
    about: "Builds a class map of every class, faster in production.",
    group: "Autoloader",
    kind: bool,
    fallback: "off",
  },
  {
    key: ["classmap-authoritative"],
    label: "Class map only",
    about: "Loads classes from the class map alone, never from the folders.",
    group: "Autoloader",
    kind: bool,
    fallback: "off",
  },
  {
    key: ["apcu-autoloader"],
    label: "Cache in APCu",
    about: "Remembers found classes in APCu between requests.",
    group: "Autoloader",
    kind: bool,
    fallback: "off",
  },
  {
    key: ["vendor-dir"],
    label: "Vendor folder",
    about: "Where packages are installed.",
    group: "Folders",
    kind: { type: "text", placeholder: "vendor" },
    fallback: "vendor",
  },
  {
    key: ["bin-dir"],
    label: "Bin folder",
    about: "Where the commands of packages are linked to.",
    group: "Folders",
    kind: { type: "text", placeholder: "vendor/bin" },
    fallback: "vendor/bin",
  },
  {
    key: ["secure-http"],
    label: "HTTPS only",
    about: "Refuses plain HTTP downloads.",
    group: "Network",
    kind: bool,
    fallback: "on",
  },
  {
    key: ["github-protocols"],
    label: "GitHub protocols",
    about: "How GitHub repositories are cloned, in order of preference.",
    group: "Network",
    kind: { type: "list", placeholder: "https" },
    fallback: "https, ssh, git",
  },
];

const MAVEN_SETTINGS: Setting[] = [
  {
    key: ["activeProfiles"],
    label: "Active profiles",
    about: "Profiles in use; their repositories are asked for artifacts too.",
    group: "Repositories",
    kind: { type: "list", placeholder: "company" },
    fallback: "those active by default",
  },
  {
    key: ["offline"],
    label: "Offline",
    about: "Builds with what the local repository has, without downloading.",
    group: "Network",
    kind: bool,
    fallback: "off",
  },
];

const MAVEN_CONFIG: Setting[] = [
  {
    key: ["--settings"],
    label: "Settings file",
    about: "The settings.xml Maven uses instead of yours; .mvn/settings.xml keeps it with the project.",
    group: "Settings",
    kind: { type: "text", placeholder: ".mvn/settings.xml" },
    fallback: "~/.m2/settings.xml",
  },
  {
    key: ["--activate-profiles"],
    label: "Profiles",
    about: "Profiles to use on top of the active ones, separated by commas.",
    group: "Settings",
    kind: { type: "text", placeholder: "company,ci" },
  },
  {
    key: ["--batch-mode"],
    label: "Batch mode",
    about: "Asks nothing and prints no download progress.",
    group: "Running",
    kind: bool,
    fallback: "off",
  },
  {
    key: ["--threads"],
    label: "Threads",
    about: "Builds modules in parallel: a number, or 1C for one per core.",
    group: "Running",
    kind: { type: "text", placeholder: "1C" },
    fallback: "1",
  },
  {
    key: ["--offline"],
    label: "Offline",
    about: "Builds with what the local repository has, without downloading.",
    group: "Running",
    kind: bool,
    fallback: "off",
  },
  {
    key: ["--update-snapshots"],
    label: "Update snapshots",
    about: "Checks for newer snapshots on every run, not once a day.",
    group: "Running",
    kind: bool,
    fallback: "off",
  },
];

const GRADLE_PROPERTIES: Setting[] = [
  {
    key: ["org.gradle.jvmargs"],
    label: "JVM arguments",
    about: "Memory and other options of the Gradle daemon.",
    group: "Daemon",
    kind: { type: "text", placeholder: "-Xmx2g" },
    fallback: "-Xmx512m",
  },
  {
    key: ["org.gradle.daemon"],
    label: "Daemon",
    about: "Keeps Gradle running between builds, so the next one starts faster.",
    group: "Daemon",
    kind: bool,
    fallback: "on",
  },
  {
    key: ["org.gradle.parallel"],
    label: "Parallel",
    about: "Builds independent projects at the same time.",
    group: "Building",
    kind: bool,
    fallback: "off",
  },
  {
    key: ["org.gradle.caching"],
    label: "Build cache",
    about: "Reuses outputs of earlier builds instead of building them again.",
    group: "Building",
    kind: bool,
    fallback: "off",
  },
  {
    key: ["org.gradle.configuration-cache"],
    label: "Configuration cache",
    about: "Skips reading the build scripts again when nothing in them changed.",
    group: "Building",
    kind: bool,
    fallback: "off",
  },
];

const CATALOG: Record<string, Setting[]> = {
  ".npmrc": NPMRC,
  "pnpm-workspace.yaml": PNPM_WORKSPACE,
  ".yarnrc.yml": YARNRC_YML,
  ".yarnrc": YARNRC,
  "bunfig.toml": BUNFIG,
  ".cargo/config.toml": CARGO_CONFIG,
  "rust-toolchain.toml": RUST_TOOLCHAIN,
  "composer.json": COMPOSER_CONFIG,
  ".mvn/settings.xml": MAVEN_SETTINGS,
  ".mvn/maven.config": MAVEN_CONFIG,
  "gradle.properties": GRADLE_PROPERTIES,
};

/** The settings the form offers for `file` in a project of `pm`. */
export const settingsFor = (file: string, pm: PackageManager | undefined): Setting[] =>
  (CATALOG[file] ?? []).filter((s) => !s.only || !pm || s.only.includes(pm));

/** Whether `key` is one the catalog of `file` knows, for any package manager. */
export const known = (file: string, key: string[]) => (CATALOG[file] ?? []).some((s) => sameKey(s.key, key));

export const sameKey = (a: string[], b: string[]) => a.length === b.length && a.every((k, i) => k === b[i]);

/** `@scope:registry` in an `.npmrc`. */
export const SCOPE_REGISTRY = /^(@[^:]+):registry$/;
/** `//host/path/:_authToken` and the other login keys of an `.npmrc`. */
export const LOGIN = /^(\/\/.+):(_authToken|_auth|_password|username|email|always-auth|certfile|keyfile)$/;

/** Keys whose values are logins and stay hidden until shown. */
export const isSecret = (key: string[]) => /(_authToken|_auth|_password|npmAuthToken|npmAuthIdent|token|password)$/i.test(key[key.length - 1] ?? "");

/** The registries of single scopes and the logins of an `.npmrc`, apart from the other settings. */
export function registriesOf(entries: ConfigEntry[]) {
  const scopes: { scope: string; entry: ConfigEntry }[] = [];
  const logins: { host: string; field: string; entry: ConfigEntry }[] = [];
  for (const entry of entries) {
    if (entry.key.length !== 1) continue;
    const scope = SCOPE_REGISTRY.exec(entry.key[0]);
    const login = LOGIN.exec(entry.key[0]);
    if (scope) scopes.push({ scope: scope[1], entry });
    else if (login) logins.push({ host: login[1], field: login[2], entry });
  }
  return { scopes, logins };
}
