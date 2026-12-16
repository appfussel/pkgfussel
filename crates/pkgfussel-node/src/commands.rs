use crate::{detect, manifest, packages, workspaces};
use nodejs_semver::Version;
use pkgfussel_core::{Change, Command, Error, PackageManager, Result, Section, Source, Step, Workspace};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// What the commands of a project depend on.
struct Context<'a> {
    pm: PackageManager,
    root: &'a Path,
    workspace: &'a Workspace,
    has_workspaces: bool,
    /// Yarn 1 refuses to add to the root of a monorepo without a flag; later versions do not know it.
    yarn_classic: bool,
}

impl<'a> Context<'a> {
    fn new(root: &'a Path, workspace: &'a Workspace) -> Result<Self> {
        let manifest = manifest::read(root)?;
        let (pm, version) = detect::package_manager(root, &manifest);
        let has_workspaces = !workspaces::patterns(root, pm, &manifest)?.is_empty();
        let yarn_classic = detect::yarn_classic(root, version.as_deref());
        Ok(Self { pm, root, workspace, has_workspaces, yarn_classic })
    }

    /// The command with the subcommand `verb`, run where it applies to the workspace.
    fn command(&self, verb: &str) -> Command {
        let in_root = self.pm == PackageManager::Npm || self.workspace.is_root();
        let cwd = if in_root { self.root } else { Path::new(&self.workspace.dir) };
        let mut command = Command::new(self.pm.command(), cwd).arg(verb);
        let monorepo_root = self.has_workspaces && self.workspace.is_root();
        match self.pm {
            PackageManager::Npm if !self.workspace.is_root() => {
                command = command.args(["--workspace", &self.workspace.path]);
            }
            PackageManager::Pnpm if monorepo_root => command = command.arg("--workspace-root"),
            PackageManager::Yarn if monorepo_root && self.yarn_classic => {
                command = command.arg("--ignore-workspace-root-check");
            }
            _ => {}
        }
        command
    }

    fn section_flag(&self, section: Section) -> Option<&'static str> {
        let npm_style = matches!(self.pm, PackageManager::Npm | PackageManager::Pnpm);
        match section {
            Section::Dependencies => None,
            Section::DevDependencies if npm_style => Some("--save-dev"),
            Section::OptionalDependencies if npm_style => Some("--save-optional"),
            Section::PeerDependencies if npm_style => Some("--save-peer"),
            Section::DevDependencies => Some("--dev"),
            Section::OptionalDependencies => Some("--optional"),
            Section::PeerDependencies => Some("--peer"),
            // Cargo only; package.json has none.
            Section::BuildDependencies | Section::Overrides => None,
        }
    }

    fn exact_flag(&self) -> &'static str {
        match self.pm {
            PackageManager::Npm | PackageManager::Pnpm => "--save-exact",
            PackageManager::Yarn
            | PackageManager::Bun
            | PackageManager::Cargo
            | PackageManager::Composer
            | PackageManager::Maven
            | PackageManager::Gradle => "--exact",
        }
    }
}

pub fn change_steps(root: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
    let cx = Context::new(root, workspace)?;
    let manifest_dir = Path::new(&workspace.dir);
    let manifest = manifest::read(manifest_dir)?;
    // Overrides are written into package.json as they are, keeping their prefix; one install follows.
    let (overrides, changes): (Vec<&Change>, Vec<&Change>) =
        changes.iter().partition(|c| c.section == Section::Overrides);
    if !overrides.is_empty() {
        let mut steps = Vec::new();
        for change in &overrides {
            let (keys, current) = override_at(manifest_dir, &change.name)?;
            let prefix = current.chars().take_while(|c| matches!(c, '^' | '~')).collect::<String>();
            steps.push(Step::SetJson {
                file: package_json(manifest_dir),
                keys,
                value: format!("{prefix}{}", change.version),
            });
        }
        if changes.is_empty() {
            steps.push(Step::Run(Command::new(cx.pm.command(), root).arg("install")));
            return Ok(steps);
        }
        let changes: Vec<Change> = changes.into_iter().cloned().collect();
        steps.extend(change_steps(root, workspace, &changes)?);
        steps.push(Step::Run(Command::new(cx.pm.command(), root).arg("install")));
        return Ok(steps);
    }
    let mut planned = Vec::new();
    for change in changes {
        let declared = declared(&manifest, change.section, &change.name).ok_or_else(|| {
            Error::not_found(format!("{} is not in {} of {}", change.name, section_key(change.section), workspace.name))
        })?;
        planned.push(plan(change, &declared)?);
    }
    let verb = if cx.pm == PackageManager::Npm { "install" } else { "add" };
    let mut steps = Vec::new();
    match cx.pm {
        PackageManager::Npm => {
            // npm saves the prefix it is told, so one command per section and kind does it all.
            for ((section, kind), specs) in grouped(&planned, |p| p.exact_spec.clone()) {
                let prefix = match kind {
                    Kind::Exact => "--save-exact",
                    Kind::Caret => "--save-prefix=^",
                    Kind::Tilde => "--save-prefix=~",
                };
                steps.push(Step::Run(cx.command(verb).args(specs).args(cx.section_flag(section)).arg(prefix)));
            }
            return Ok(steps);
        }
        PackageManager::Yarn => {
            // Yarn's lockfile is keyed by the range itself, so the range goes in as it is saved.
            // It installs the newest version the range allows, which is the chosen one for an
            // update to the newest release of a line.
            for ((section, kind), specs) in grouped(&planned, |p| format!("{}@{}", p.name, p.saved)) {
                let exact = (kind == Kind::Exact).then(|| cx.exact_flag());
                steps.push(Step::Run(cx.command(verb).args(specs).args(cx.section_flag(section)).args(exact)));
            }
            return Ok(steps);
        }
        PackageManager::Pnpm | PackageManager::Bun => {}
        PackageManager::Cargo | PackageManager::Composer | PackageManager::Maven | PackageManager::Gradle => {
            return Err(Error::internal(format!("{} in a Node project", cx.pm.command())));
        }
    }
    // The others save an exact version as it is: install exactly, then put the prefix back, and
    // install once more so the lockfile knows the range. The locked version satisfies it and stays.
    let mut groups: BTreeMap<Section, Vec<String>> = BTreeMap::new();
    for p in &planned {
        groups.entry(p.section).or_default().push(p.exact_spec.clone());
    }
    for (section, specs) in groups {
        let command = cx.command(verb).args(specs).args(cx.section_flag(section)).arg(cx.exact_flag());
        steps.push(Step::Run(command));
    }
    let file = manifest_dir.join("package.json").to_string_lossy().into_owned();
    let ranged: Vec<_> = planned.iter().filter(|p| p.kind != Kind::Exact).collect();
    for p in &ranged {
        let keys = vec![section_key(p.section).to_owned(), p.name.clone()];
        steps.push(Step::SetJson { file: file.clone(), keys, value: p.saved.clone() });
    }
    if !ranged.is_empty() {
        steps.push(Step::Run(Command::new(cx.pm.command(), root).arg("install")));
    }
    Ok(steps)
}

pub fn range_steps(root: &Path, workspace: &Workspace, name: &str, section: Section, range: &str) -> Result<Vec<Step>> {
    let range = range.trim();
    if section == Section::Overrides {
        // An override takes whatever the package manager does: a range, `npm:other@1`, `$dep`.
        if range.is_empty() {
            return Err(Error::invalid("An override needs a value"));
        }
        let cx = Context::new(root, workspace)?;
        let (keys, _) = override_at(Path::new(&workspace.dir), name)?;
        return Ok(vec![
            Step::SetJson { file: package_json(Path::new(&workspace.dir)), keys, value: range.to_owned() },
            Step::Run(Command::new(cx.pm.command(), root).arg("install")),
        ]);
    }
    if nodejs_semver::Range::parse(range).is_err() {
        return Err(Error::invalid(format!("{range} is not a version range")));
    }
    let cx = Context::new(root, workspace)?;
    let manifest_dir = Path::new(&workspace.dir);
    let manifest = manifest::read(manifest_dir)?;
    let declared = declared(&manifest, section, name)
        .ok_or_else(|| Error::not_found(format!("{name} is not in {} of {}", section_key(section), workspace.name)))?;
    let value = match packages::source(name, &declared) {
        Source::Registry { name: target, .. } if target != name => format!("npm:{target}@{range}"),
        Source::Registry { .. } => range.to_owned(),
        Source::Catalog { .. } => {
            return Err(Error::unsupported(format!(
                "{name} takes its range from a pnpm catalog; change it in pnpm-workspace.yaml"
            )));
        }
        _ => return Err(Error::unsupported(format!("{name} does not come from a registry: {declared}"))),
    };
    let file = manifest_dir.join("package.json").to_string_lossy().into_owned();
    // The package manager resolves the new range itself; an installed version it allows stays.
    Ok(vec![
        Step::SetJson { file, keys: vec![section_key(section).to_owned(), name.to_owned()], value },
        Step::Run(Command::new(cx.pm.command(), root).arg("install")),
    ])
}

fn package_json(dir: &Path) -> String {
    dir.join("package.json").to_string_lossy().into_owned()
}

/// Where the override `key` (`a>b` for a nested one) is in the package.json in `dir`, and its value.
fn override_at(dir: &Path, key: &str) -> Result<(Vec<String>, String)> {
    let text = std::fs::read_to_string(dir.join("package.json"))?;
    let doc: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| Error::invalid(format!("package.json: {e}")))?;
    let walk = |base: &[&str], path: &[&str]| -> Option<(Vec<String>, String)> {
        let mut keys: Vec<String> = base.iter().map(|k| (*k).to_owned()).collect();
        let mut at = base.iter().try_fold(&doc, |v, k| v.get(k))?;
        for part in path {
            at = at.get(part)?;
            keys.push((*part).to_owned());
        }
        match at {
            serde_json::Value::String(v) => Some((keys, v.clone())),
            serde_json::Value::Object(o) => {
                keys.push(".".to_owned());
                o.get(".")?.as_str().map(|v| (keys, v.to_owned()))
            }
            _ => None,
        }
    };
    let nested: Vec<&str> = key.split('>').collect();
    walk(&["overrides"], &nested)
        .or_else(|| walk(&["resolutions"], &[key]))
        .or_else(|| walk(&["pnpm", "overrides"], &[key]))
        .ok_or_else(|| {
            Error::unsupported(format!(
                "The override of {key} is not in package.json; change it in pnpm-workspace.yaml"
            ))
        })
}

/// `name@range` into `section`; a plain version is saved as it is.
pub fn add_steps(root: &Path, workspace: &Workspace, name: &str, section: Section, range: &str) -> Result<Vec<Step>> {
    let range = range.trim();
    if nodejs_semver::Range::parse(range).is_err() {
        return Err(Error::invalid(format!("{range} is not a version range")));
    }
    if name.trim().is_empty() || name.contains(char::is_whitespace) {
        return Err(Error::invalid(format!("\"{name}\" is no package name")));
    }
    if section == Section::BuildDependencies {
        return Err(Error::invalid("package.json has no build dependencies"));
    }
    let cx = Context::new(root, workspace)?;
    let verb = if cx.pm == PackageManager::Npm { "install" } else { "add" };
    let exact = Version::parse(range).is_ok().then(|| cx.exact_flag());
    let command = cx.command(verb).arg(format!("{name}@{range}")).args(cx.section_flag(section)).args(exact);
    Ok(vec![Step::Run(command)])
}

pub fn remove_command(root: &Path, workspace: &Workspace, names: &[String]) -> Result<Command> {
    if names.is_empty() {
        return Err(Error::invalid("Nothing to remove"));
    }
    let cx = Context::new(root, workspace)?;
    let verb = if cx.pm == PackageManager::Npm { "uninstall" } else { "remove" };
    Ok(cx.command(verb).args(names.iter().cloned()))
}

fn section_key(section: Section) -> &'static str {
    match section {
        Section::Dependencies => "dependencies",
        Section::DevDependencies => "devDependencies",
        Section::PeerDependencies => "peerDependencies",
        Section::OptionalDependencies => "optionalDependencies",
        Section::BuildDependencies => "buildDependencies",
        Section::Overrides => "overrides",
    }
}

fn declared(manifest: &manifest::Manifest, section: Section, name: &str) -> Option<String> {
    let map = match section {
        Section::Dependencies => &manifest.dependencies,
        Section::DevDependencies => &manifest.dev_dependencies,
        Section::PeerDependencies => &manifest.peer_dependencies,
        Section::OptionalDependencies => &manifest.optional_dependencies,
        Section::BuildDependencies | Section::Overrides => return None,
    };
    map.get(name).map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Caret,
    Tilde,
    Exact,
}

/// One change as the package manager gets it.
struct Planned {
    name: String,
    section: Section,
    kind: Kind,
    /// `name@1.2.3`, or `alias@npm:name@1.2.3`.
    exact_spec: String,
    /// What package.json holds afterwards, e.g. `^1.2.3` or `npm:name@^1.2.3`.
    saved: String,
}

fn plan(change: &Change, declared: &str) -> Result<Planned> {
    let name = change.name.as_str();
    let version = change.version.as_str();
    match packages::source(name, declared) {
        Source::Registry { name: target, range } => {
            let kind = kind_of(&range);
            let prefix = match kind {
                Kind::Caret => "^",
                Kind::Tilde => "~",
                Kind::Exact => "",
            };
            // An alias stays one.
            let (exact_spec, saved) = if target == name {
                (format!("{name}@{version}"), format!("{prefix}{version}"))
            } else {
                (format!("{name}@npm:{target}@{version}"), format!("npm:{target}@{prefix}{version}"))
            };
            Ok(Planned { name: name.to_owned(), section: change.section, kind, exact_spec, saved })
        }
        Source::Catalog { .. } => Err(Error::unsupported(format!(
            "{name} takes its version from a pnpm catalog; change it in pnpm-workspace.yaml"
        ))),
        Source::Workspace => Err(Error::unsupported(format!("{name} is a workspace of this project"))),
        Source::Override { .. } => Err(Error::unsupported(format!("The override of {name} is edited in package.json"))),
        Source::Local | Source::Git | Source::Url | Source::Platform => {
            Err(Error::unsupported(format!("{name} does not come from a registry: {declared}")))
        }
    }
}

/// The specs of `planned` by section and kind of range, in a stable order.
fn grouped(planned: &[Planned], spec: impl Fn(&Planned) -> String) -> BTreeMap<(Section, Kind), Vec<String>> {
    let mut groups: BTreeMap<(Section, Kind), Vec<String>> = BTreeMap::new();
    for p in planned {
        groups.entry((p.section, p.kind)).or_default().push(spec(p));
    }
    groups
}

/// The kind of `range`: `^`, `~` or an exact version; anything else is treated as `^`.
fn kind_of(range: &str) -> Kind {
    let range = range.trim();
    if range.starts_with('~') {
        Kind::Tilde
    } else if Version::parse(range.trim_start_matches('=')).is_ok() {
        Kind::Exact
    } else {
        Kind::Caret
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_are_set_where_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("package.json"),
            r#"{"overrides": {"vite-plugin": {"@vitejs/devtools": "^0.8.3"}, "foo": {".": "~1.0.0"}},
                "pnpm": {"overrides": {"a>b": "3"}}}"#,
        )
        .unwrap();
        let ws = Workspace { name: "demo".into(), path: ".".into(), dir: root.to_string_lossy().into_owned() };
        let set = |steps: Vec<Step>| -> Vec<(Vec<String>, String)> {
            steps
                .into_iter()
                .filter_map(|s| if let Step::SetJson { keys, value, .. } = s { Some((keys, value)) } else { None })
                .collect()
        };
        let change = |name: &str| Change { name: name.into(), section: Section::Overrides, version: "1.2.3".into() };
        let keys = |k: &[&str]| k.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            set(change_steps(root, &ws, &[change("vite-plugin>@vitejs/devtools"), change("foo")]).unwrap()),
            [
                (keys(&["overrides", "vite-plugin", "@vitejs/devtools"]), "^1.2.3".to_owned()),
                (keys(&["overrides", "foo", "."]), "~1.2.3".to_owned())
            ]
        );
        assert_eq!(
            set(range_steps(root, &ws, "a>b", Section::Overrides, "npm:other@2").unwrap()),
            [(keys(&["pnpm", "overrides", "a>b"]), "npm:other@2".to_owned())]
        );
        assert!(range_steps(root, &ws, "missing", Section::Overrides, "1").is_err());
    }

    #[test]
    fn kinds_of_ranges() {
        assert_eq!(kind_of("^1.2.0"), Kind::Caret);
        assert_eq!(kind_of("~5.4.0"), Kind::Tilde);
        assert_eq!(kind_of("1.2.0"), Kind::Exact);
        assert_eq!(kind_of("=1.2.0"), Kind::Exact);
        assert_eq!(kind_of("latest"), Kind::Caret);
        assert_eq!(kind_of(">=1 <3"), Kind::Caret);
    }

    fn planned(name: &str, declared: &str, version: &str) -> Result<(String, String)> {
        let change = Change { name: name.into(), section: Section::Dependencies, version: version.into() };
        plan(&change, declared).map(|p| (p.exact_spec, p.saved))
    }

    #[test]
    fn specs() {
        assert_eq!(planned("left-pad", "^1.1.0", "1.3.0").unwrap(), ("left-pad@1.3.0".into(), "^1.3.0".into()));
        assert_eq!(
            planned("my-lodash", "npm:lodash@~4.17.0", "4.17.21").unwrap(),
            ("my-lodash@npm:lodash@4.17.21".into(), "npm:lodash@~4.17.21".into())
        );
        assert_eq!(planned("a", "catalog:", "1.0.0").unwrap_err().kind, pkgfussel_core::ErrorKind::Unsupported);
        assert_eq!(planned("b", "workspace:*", "1.0.0").unwrap_err().kind, pkgfussel_core::ErrorKind::Unsupported);
    }
}
