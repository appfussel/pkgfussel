use serde::{Deserialize, Serialize};
use specta::Type;

/// A kind of project the app knows; one implementation of [`crate::Ecosystem`] each, Kotlin sharing Java's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum EcosystemKind {
    Node,
    Rust,
    Php,
    /// Java and the other JVM languages, built with Maven or Gradle.
    Java,
    /// A JVM project that uses Kotlin; built and handled like [`EcosystemKind::Java`].
    Kotlin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PackageManager {
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Cargo,
    Composer,
    Maven,
    Gradle,
}

impl PackageManager {
    /// The name of its executable, which is also how people call it.
    pub fn command(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
            Self::Cargo => "cargo",
            Self::Composer => "composer",
            Self::Maven => "mvn",
            Self::Gradle => "gradle",
        }
    }
}

/// What detection found in a project folder for one ecosystem.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EcosystemInfo {
    pub kind: EcosystemKind,
    pub package_manager: PackageManager,
    /// The version the project asks for, e.g. from `packageManager` in package.json.
    pub package_manager_version: Option<String>,
    /// Whether the project is split into workspaces.
    pub has_workspaces: bool,
}

/// One package of a project: the root itself or a member of a monorepo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    /// The package name, or the folder name when it has none.
    pub name: String,
    /// Relative to the project root with `/` separators; `.` for the root.
    pub path: String,
    /// The absolute folder.
    pub dir: String,
}

impl Workspace {
    pub fn is_root(&self) -> bool {
        self.path == "."
    }
}

/// Where a dependency is declared in the manifest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    #[default]
    Dependencies,
    DevDependencies,
    PeerDependencies,
    OptionalDependencies,
    /// Cargo's `[build-dependencies]`, for build scripts.
    BuildDependencies,
    /// Versions forced on the whole tree: npm's and bun's `overrides`, yarn's `resolutions`, pnpm's
    /// `overrides`, Cargo's `[patch]`. Only read here, never changed.
    Overrides,
}

/// Where a declared dependency comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Source {
    /// From the registry, under `name` (differs from the dependency's name for an alias).
    Registry {
        name: String,
        range: String,
    },
    /// Another workspace of the same project.
    Workspace,
    /// A range taken from a pnpm catalog; `catalog` is empty for the default one.
    Catalog {
        catalog: String,
    },
    /// A folder or tarball on disk.
    Local,
    Git,
    /// A tarball from a URL.
    Url,
    /// What the platform provides, e.g. PHP itself or one of its extensions: required, never installed.
    Platform,
    /// An override; `target` is the package it applies to, as the key names it (`a>b`, `**/b`, `b@1`).
    Override {
        target: String,
    },
}

/// A dependency of one workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub name: String,
    pub section: Section,
    /// The range or specifier as written in the manifest.
    pub declared: String,
    pub source: Source,
    /// The installed version; `None` when it is not installed.
    pub installed: Option<String>,
    /// What the installed package says it is, from its own manifest.
    pub description: Option<String>,
    /// The Kotlin Multiplatform platforms it is declared for, like `common`, `android` or `ios`;
    /// empty outside such projects.
    pub platforms: Vec<String>,
}

/// A folder the user opened, with every ecosystem found in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// The absolute folder, without symlinks.
    pub root: String,
    /// The folder name.
    pub name: String,
    pub ecosystems: Vec<EcosystemInfo>,
}

/// How far an update goes, from the installed version to another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum UpdateKind {
    /// Nothing newer.
    #[default]
    None,
    /// Only the pre-release part changes, e.g. `2.0.0-rc.1` → `2.0.0`.
    Prerelease,
    Patch,
    Minor,
    Major,
}

impl UpdateKind {
    /// How far a newer `to` is from `from` (major, minor, patch), by what may break as caret
    /// ranges see it: before 1.0 the first part that is not 0 is the breaking one, so
    /// `0.4.2 → 0.5.0` and `0.0.3 → 0.0.4` are major updates and `0.4.2 → 0.4.3` a patch.
    pub fn between(from: [u64; 3], to: [u64; 3]) -> Self {
        match (0..3).find(|&i| from[i] != to[i]) {
            None => Self::Prerelease,
            Some(i) if i <= breaking_part(from) => Self::Major,
            Some(1) => Self::Minor,
            Some(_) => Self::Patch,
        }
    }
}

/// Whether `to` is in the same compatible line as `from`: the same parts up to the breaking one.
pub fn compatible(from: [u64; 3], to: [u64; 3]) -> bool {
    from[..=breaking_part(from)] == to[..=breaking_part(from)]
}

fn breaking_part(version: [u64; 3]) -> usize {
    version.iter().position(|&n| n != 0).unwrap_or(2)
}

/// What the registry says about one dependency of a workspace.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PackageStatus {
    pub name: String,
    pub section: Section,
    /// The newest release (the `latest` tag for npm).
    pub latest: Option<String>,
    /// The newest version the declared range allows.
    pub wanted: Option<String>,
    /// From the installed version (or the range's lowest, when not installed) to `latest`.
    pub update: UpdateKind,
    /// The same, to `wanted`.
    pub wanted_update: UpdateKind,
    /// The newest release with the same major and minor version, when newer: a patch update.
    pub newest_patch: Option<String>,
    /// The newest release with the same major version, when newer: a minor or patch update.
    pub newest_minor: Option<String>,
    /// The deprecation message of the installed version.
    pub deprecated: Option<String>,
    /// Why the registry could not tell, e.g. a private registry that wants a login.
    pub error: Option<String>,
    /// Whether it comes from the cache because the registry could not be reached.
    pub stale: bool,
}

/// Registry data for every dependency of a workspace.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReport {
    pub packages: Vec<PackageStatus>,
    /// Some data is old: the registry could not be reached and the cache had to do.
    pub stale: bool,
}

/// A package the registry's search found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub name: String,
    /// The newest release.
    pub version: Option<String>,
    pub description: Option<String>,
    /// Downloads in the last month or so, as the registry counts them.
    pub downloads: Option<u64>,
}

/// One published version of a package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub version: String,
    /// ISO 8601 time of publishing, when the registry tells.
    pub published: Option<String>,
    pub deprecated: Option<String>,
}

/// Everything the details pane shows about a package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PackageDetails {
    pub name: String,
    pub description: Option<String>,
    pub license: Option<String>,
    pub homepage: Option<String>,
    /// The repository as a web page, e.g. `https://github.com/owner/repo`.
    pub repository: Option<String>,
    /// The package's page on the registry's website, when it has one.
    pub page: Option<String>,
    pub latest: Option<String>,
    /// Newest first.
    pub versions: Vec<VersionInfo>,
    pub stale: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum NotesSource {
    GithubReleases,
    Changelog,
}

/// The notes of one release, as Markdown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseNote {
    pub version: String,
    pub title: String,
    pub date: Option<String>,
    pub body: String,
    pub url: Option<String>,
}

/// The release notes between two versions, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseNotes {
    pub notes: Vec<ReleaseNote>,
    pub source: Option<NotesSource>,
    /// Where to read on, e.g. the releases page or the changelog.
    pub url: Option<String>,
    /// Why there are none, when a source failed.
    pub message: Option<String>,
}

/// A dependency to set to another version, keeping its section and the kind of its range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub name: String,
    pub section: Section,
    pub version: String,
}

/// A package manager call, as the console shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
    /// The folder it runs in.
    pub cwd: String,
    /// Environment variables set for it, on top of the app's own.
    pub env: Vec<(String, String)>,
}

impl Command {
    pub fn new(program: &str, cwd: &std::path::Path) -> Self {
        Self { program: program.to_owned(), args: Vec::new(), cwd: cwd.to_string_lossy().into_owned(), env: Vec::new() }
    }

    pub fn env(mut self, name: &str, value: impl Into<String>) -> Self {
        self.env.push((name.to_owned(), value.into()));
        self
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I: IntoIterator<Item = S>, S: Into<String>>(mut self, args: I) -> Self {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// How it would be typed into a shell.
    pub fn display(&self) -> String {
        let quote = |a: &String| {
            if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || "@/._-^~=:+".contains(c)) {
                a.clone()
            } else {
                format!("'{}'", a.replace('\'', "'\\''"))
            }
        };
        let env = self.env.iter().map(|(name, value)| format!("{name}={}", quote(value)));
        env.chain(std::iter::once(self.program.clone()))
            .chain(self.args.iter().map(quote))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// One step of applying changes: a command, or an edit the app makes itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Step {
    Run(Command),
    /// Sets the string at `keys` in the JSON file `file`, e.g. a range in package.json.
    SetJson {
        file: String,
        keys: Vec<String>,
        value: String,
    },
    /// Sets the string at `keys` in the TOML file `file`, e.g. a version requirement in Cargo.toml.
    SetToml {
        file: String,
        keys: Vec<String>,
        value: String,
    },
    /// Writes `content` to `file`, which was read when the steps were made; `summary` says what changes.
    WriteFile {
        file: String,
        content: String,
        summary: String,
    },
}

impl Step {
    /// What the console shows for it.
    pub fn display(&self) -> String {
        match self {
            Self::Run(command) => command.display(),
            Self::SetJson { file, keys, value } | Self::SetToml { file, keys, value } => {
                format!("set {} to {value} in {file}", keys.join("."))
            }
            Self::WriteFile { file, summary, .. } => format!("{summary} in {file}"),
        }
    }
}

/// The disk usage of one installed package, its own files only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SizeEntry {
    /// The name it is installed under.
    pub name: String,
    /// The name in its own manifest; differs for an alias.
    pub package: String,
    pub version: Option<String>,
    /// Bytes on disk; a file that is also in another package counts for the first one only.
    pub size: u64,
    pub files: u32,
}

/// A dependency of the workspace with what it pulls in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DirectSize {
    pub section: Section,
    #[serde(flatten)]
    pub entry: SizeEntry,
    /// The unpacked size the registry tells for the installed version.
    pub registry_size: Option<u64>,
    /// Its own size and that of everything it depends on, directly or not.
    pub installed: u64,
    /// The packages only this dependency pulls in, largest first.
    pub exclusive: Vec<SizeEntry>,
    /// Another workspace or a local folder: not measured.
    pub linked: bool,
    pub missing: bool,
}

/// The sizes of a workspace's dependencies.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SizeReport {
    pub packages: Vec<DirectSize>,
    /// Packages pulled in by more than one dependency, largest first.
    pub shared: Vec<SizeEntry>,
    /// Everything together, each file once.
    pub total: u64,
    /// How many installed packages that is.
    pub count: u32,
}

/// The installed packages of a workspace and what depends on what.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DependencyGraph {
    pub nodes: Vec<DependencyNode>,
    /// The workspace's own dependencies, in the order of the manifest.
    pub roots: Vec<DependencyRoot>,
}

/// One installed package. The same name and version can be installed more than once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DependencyNode {
    pub name: String,
    pub version: Option<String>,
    /// The nodes it depends on.
    pub deps: Vec<u32>,
}

/// A dependency of the workspace; `node` is missing when it is not installed or linked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DependencyRoot {
    pub name: String,
    pub section: Section,
    pub node: Option<u32>,
}

/// How bad a vulnerability is, as the advisory rates it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Info,
    Low,
    Moderate,
    High,
    Critical,
}

/// A published vulnerability of a package.
#[derive(Clone, Debug, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Advisory {
    pub id: String,
    pub title: String,
    pub url: Option<String>,
    pub severity: Severity,
    /// The affected versions, as a range.
    pub vulnerable: String,
    pub cvss: Option<f64>,
    pub cwe: Vec<String>,
    /// The first release after the installed version that it no longer affects.
    pub fixed: Option<String>,
}

/// An installed package with known vulnerabilities.
#[derive(Clone, Debug, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AuditFinding {
    /// The node in the report's graph.
    pub node: u32,
    pub advisories: Vec<Advisory>,
    /// The first release after the installed version that none of them affects.
    pub fix: Option<String>,
}

/// The known vulnerabilities of a workspace's installed packages.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AuditReport {
    pub graph: DependencyGraph,
    pub findings: Vec<AuditFinding>,
    /// How many different packages were asked about.
    pub checked: u32,
    /// Registries that could not answer, and why.
    pub problems: Vec<String>,
    /// Some answers are old ones from the cache.
    pub stale: bool,
}

/// An installed version of a package and the advisories that concern it.
#[derive(Clone, Debug, PartialEq)]
pub struct Vulnerable {
    pub name: String,
    pub version: String,
    pub advisories: Vec<Advisory>,
    /// The first release after `version` that none of them affects.
    pub fix: Option<String>,
}

impl Vulnerable {
    /// Fills in `fixed` of each advisory and `fix`: `published` are the releases to pick from,
    /// `affects` tells whether advisory number `i` concerns a version.
    pub fn with_fixes<V: Ord + ToString>(
        mut self,
        installed: &V,
        published: &[V],
        affects: impl Fn(usize, &V) -> bool,
    ) -> Self {
        let first = |unaffected: &dyn Fn(&V) -> bool| {
            published.iter().filter(|v| *v > installed && unaffected(v)).min().map(ToString::to_string)
        };
        for (i, advisory) in self.advisories.iter_mut().enumerate() {
            advisory.fixed = first(&|v| !affects(i, v));
        }
        let count = self.advisories.len();
        self.fix = first(&|v| (0..count).all(|i| !affects(i, v)));
        self
    }
}

/// What registries know about the vulnerabilities of some packages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advisories {
    /// Each affected installed version.
    pub found: Vec<Vulnerable>,
    pub problems: Vec<String>,
    pub stale: bool,
}

/// A file in the project root that configures the package manager.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    /// The file name, e.g. `.npmrc`.
    pub name: String,
    /// What it sets, in a few words.
    pub about: String,
    /// The file's text; empty when it does not exist.
    pub content: String,
    pub exists: bool,
    pub format: ConfigFormat,
    /// Its settings one by one; `None` when the text cannot be read as `format`.
    pub entries: Option<Vec<ConfigEntry>>,
    /// Why the settings cannot be read, when they cannot.
    pub problem: Option<String>,
    /// The part of the file it is, when it is not the whole file, e.g. `config` in composer.json.
    pub section: Option<String>,
}

/// How a config file is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ConfigFormat {
    /// `key=value` lines, like `.npmrc`.
    Ini,
    /// `key "value"` lines of yarn 1's `.yarnrc`.
    YarnClassic,
    Yaml,
    Toml,
    /// A JSON object, like Composer's `config`.
    Json,
    /// An XML file like Maven's settings.xml.
    Xml,
    /// Command line arguments, one per line, like Maven's maven.config.
    Arguments,
}

/// One setting of a config file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConfigEntry {
    /// The path to it: one part, or more for nested TOML tables like `install.exact`.
    pub key: Vec<String>,
    pub value: ConfigValue,
    /// The comment after the value, or the comment lines right above it.
    pub comment: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum ConfigValue {
    /// A single value; booleans and numbers as their text.
    Text {
        value: String,
    },
    List {
        items: Vec<String>,
    },
    /// Something nested, shown as its text and only changed as text.
    Complex {
        text: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advisory(id: &str) -> Advisory {
        Advisory {
            id: id.into(),
            title: String::new(),
            url: None,
            severity: Severity::High,
            vulnerable: String::new(),
            cvss: None,
            cwe: Vec::new(),
            fixed: None,
        }
    }

    #[test]
    fn fixes_after_the_installed_version() {
        let found = Vulnerable {
            name: "a".into(),
            version: "3".into(),
            advisories: vec![advisory("A"), advisory("B")],
            fix: None,
        };
        // A affects below 5, B 3 to 7 and 9; published are 1 to 10.
        let published: Vec<u32> = (1..=10).collect();
        let affects = |i: usize, v: &u32| if i == 0 { *v < 5 } else { (3..=7).contains(v) || *v == 9 };
        let found = found.with_fixes(&3, &published, affects);
        assert_eq!(found.advisories[0].fixed.as_deref(), Some("5"));
        assert_eq!(found.advisories[1].fixed.as_deref(), Some("8"));
        assert_eq!(found.fix.as_deref(), Some("8"));
        let none = Vulnerable { name: "a".into(), version: "3".into(), advisories: vec![advisory("A")], fix: None };
        assert_eq!(none.with_fixes(&3, &published, |_, _| true).fix, None);
    }
}

/// A Java installation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Jdk {
    /// Its folder, the one `JAVA_HOME` names.
    pub home: String,
    /// The full version, like `21.0.11`.
    pub version: String,
    /// The feature version: 21.
    pub feature: u32,
    /// Who built it, if it says.
    pub vendor: String,
}

/// The Javas a project's build can run on.
#[derive(Clone, Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JavaChoice {
    /// Found where JDKs are usually installed, newest first.
    pub installed: Vec<Jdk>,
    /// The one `JAVA_HOME` or the `java` in PATH gives.
    pub default: Option<Jdk>,
    /// The one picked when nothing is chosen: the default, or an older one the build's Gradle supports.
    pub automatic: Option<Jdk>,
    /// The Gradle version of the build's wrapper.
    pub gradle: Option<String>,
    /// The newest Java that Gradle runs on.
    pub newest: Option<u32>,
    /// Whether the build sets its Java itself with `org.gradle.java.home`.
    pub set_by_build: bool,
}

/// A platform of a multiplatform project, as packages name it, and the platforms whose
/// dependencies it gets too: `ios` gets those of `apple`, `native` and `common`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Platform {
    pub name: String,
    /// The platforms right above it; only `common` has none.
    pub parents: Vec<String>,
}
