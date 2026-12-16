//! What Cargo runs to change the crates of a workspace.

use crate::lock::Lock;
use crate::manifest::{self, Spec};
use pkgfussel_core::{Change, Command, Error, Result, Section, Step, Workspace};
use semver::{Version, VersionReq};
use std::path::{Path, PathBuf};
use toml_edit::DocumentMut;

/// A section and, for `[target.'…'.dependencies]`, the platform: what one `cargo remove` call covers.
type Group = (Section, Option<String>);

/// The workspace's manifest, the root it belongs to, its crates and the lockfile.
pub(crate) struct Context {
    pub dir: PathBuf,
    pub root: PathBuf,
    pub specs: Vec<Spec>,
    pub lock: Lock,
    /// The member's own name and version, to find it in the lockfile.
    pub member: Option<(String, Option<String>)>,
    pub virtual_root: bool,
}

impl Context {
    pub fn new(workspace: &Workspace) -> Result<Self> {
        let dir = PathBuf::from(&workspace.dir);
        let doc = manifest::read(&dir)?;
        let root = manifest::workspace_root(&dir).unwrap_or_else(|| dir.clone());
        let root_doc: Option<DocumentMut> = if root == dir { None } else { manifest::read(&root).ok() };
        let base = root_doc.as_ref().unwrap_or(&doc);
        let virtual_root = !doc.contains_key("package");
        let specs = if virtual_root {
            manifest::workspace_dependencies(&doc)
        } else {
            manifest::dependencies(&doc, Some(base))
        };
        let member = manifest::package_name(&doc).map(|n| (n, manifest::package_version(&doc, Some(base))));
        Ok(Self { lock: Lock::read(&root), dir, root, specs, member, virtual_root })
    }

    fn spec(&self, name: &str, section: Section) -> Result<&Spec> {
        let spec = self
            .specs
            .iter()
            .find(|s| s.name == name && s.section == section)
            .ok_or_else(|| Error::not_found(format!("{name} is not a dependency here")))?;
        if spec.path.is_some() || spec.git.is_some() || spec.registry.is_some() || spec.version.is_none() {
            return Err(Error::invalid(format!("{name} does not come from crates.io")));
        }
        Ok(spec)
    }

    /// The manifest that holds the version requirement of `spec`.
    fn manifest_of(&self, spec: &Spec) -> String {
        let dir = if spec.inherited { &self.root } else { &self.dir };
        dir.join("Cargo.toml").to_string_lossy().into_owned()
    }

    fn installed(&self, spec: &Spec) -> Option<String> {
        let member = self.member.as_ref().and_then(|(n, v)| self.lock.member(n, v.as_deref()));
        self.lock.version_of(member, spec.crate_name(), spec.version.as_deref())
    }

    fn cargo(&self, dir: &Path) -> Command {
        Command::new("cargo", dir)
    }

    /// Moves the lockfile to `version` of `spec`; a crate the lockfile does not have yet is
    /// resolved first, which keeps every locked version as it is.
    fn lock_to(&self, spec: &Spec, version: Option<&str>, steps: &mut Vec<Step>) {
        let installed = self.installed(spec);
        if installed.is_none() {
            steps.push(Step::Run(self.cargo(&self.root).arg("fetch")));
        }
        let package = match &installed {
            Some(v) => format!("{}@{v}", spec.crate_name()),
            None => spec.crate_name().to_owned(),
        };
        let command = self.cargo(&self.root).args(["update", "--package", &package]);
        steps.push(Step::Run(match version {
            Some(v) => command.args(["--precise", v]),
            None => command,
        }));
    }
}

/// Sets each crate of `changes` to exactly its version. A requirement that does not allow it
/// gets the new version in the same form (`1.2` → `1.4`, `~0.4.3` → `~0.5.1`, `=2.0.0` → `=2.1.0`).
pub fn change_steps(workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
    let cx = Context::new(workspace)?;
    let mut steps = Vec::new();
    for change in changes {
        let spec = cx.spec(&change.name, change.section)?;
        let target = Version::parse(&change.version)
            .map_err(|_| Error::invalid(format!("{} is not a version", change.version)))?;
        let declared = spec.version.as_deref().unwrap_or("*");
        let allows = VersionReq::parse(declared).is_ok_and(|r| r.matches(&target));
        if !allows {
            steps.push(Step::SetToml {
                file: cx.manifest_of(spec),
                keys: spec.version_keys(),
                value: moved(declared, &target)?,
            });
        }
        cx.lock_to(spec, Some(&change.version), &mut steps);
    }
    Ok(steps)
}

/// Writes `range` as the requirement of the crate and lets Cargo pick what it allows.
pub fn range_steps(workspace: &Workspace, name: &str, section: Section, range: &str) -> Result<Vec<Step>> {
    VersionReq::parse(range).map_err(|e| Error::invalid(format!("{range} is no version requirement: {e}")))?;
    let cx = Context::new(workspace)?;
    let spec = cx.spec(name, section)?;
    let mut steps =
        vec![Step::SetToml { file: cx.manifest_of(spec), keys: spec.version_keys(), value: range.to_owned() }];
    cx.lock_to(spec, None, &mut steps);
    Ok(steps)
}

/// `cargo add name@range` into `section` of the member.
pub fn add_steps(workspace: &Workspace, name: &str, section: Section, range: &str) -> Result<Vec<Step>> {
    let range = range.trim();
    VersionReq::parse(range).map_err(|e| Error::invalid(format!("{range} is no version requirement: {e}")))?;
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(Error::invalid(format!("\"{name}\" is no crate name")));
    }
    let cx = Context::new(workspace)?;
    if cx.virtual_root {
        return Err(Error::invalid("The workspace root has no crates of its own; add to one of its members"));
    }
    let flag = match section {
        Section::Dependencies => None,
        Section::DevDependencies => Some("--dev"),
        Section::BuildDependencies => Some("--build"),
        Section::OptionalDependencies => Some("--optional"),
        Section::PeerDependencies => return Err(Error::invalid("Cargo has no peer dependencies")),
        Section::Overrides => return Err(Error::invalid("Patches are edited in Cargo.toml")),
    };
    Ok(vec![Step::Run(cx.cargo(&cx.dir).arg("add").arg(format!("{name}@{range}")).args(flag))])
}

/// `cargo remove` once per section (and platform), since each call takes one.
pub fn remove_steps(workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
    let cx = Context::new(workspace)?;
    if cx.virtual_root {
        return Err(Error::invalid("The workspace root has no crates of its own; remove them from its members"));
    }
    let mut groups: Vec<(Group, Vec<String>)> = Vec::new();
    for name in names {
        let found: Vec<&Spec> = cx.specs.iter().filter(|s| &s.name == name).collect();
        if found.is_empty() {
            return Err(Error::not_found(format!("{name} is not a dependency of {}", workspace.name)));
        }
        for spec in found {
            let section =
                if spec.section == Section::OptionalDependencies { Section::Dependencies } else { spec.section };
            let key = (section, spec.target().map(str::to_owned));
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, names)) => names.push(name.clone()),
                None => groups.push((key, vec![name.clone()])),
            }
        }
    }
    Ok(groups
        .into_iter()
        .map(|((section, target), names)| {
            let flag = match section {
                Section::DevDependencies => Some("--dev"),
                Section::BuildDependencies => Some("--build"),
                _ => None,
            };
            let target = target.map(|t| ["--target".to_owned(), t]).into_iter().flatten();
            Step::Run(cx.cargo(&cx.dir).arg("remove").args(names).args(flag).args(target))
        })
        .collect())
}

/// `declared` moved to `target`, in the same form and with as many parts.
fn moved(declared: &str, target: &Version) -> Result<String> {
    let declared = declared.trim();
    let complex = declared.contains([',', '*', '<', '>', 'x', 'X']) || declared.is_empty();
    if complex {
        return Err(Error::invalid(format!("\"{declared}\" cannot simply move to {target}; change the range instead")));
    }
    let (op, rest) = match declared.chars().next() {
        Some(c @ ('=' | '~' | '^')) => (c.to_string(), declared[1..].trim()),
        _ => (String::new(), declared),
    };
    let parts = rest.split('.').count().clamp(1, 3);
    let version = if op == "=" || !target.pre.is_empty() || parts == 3 {
        target.to_string()
    } else {
        [target.major, target.minor, target.patch][..parts].iter().map(u64::to_string).collect::<Vec<_>>().join(".")
    };
    Ok(format!("{op}{version}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved_to(declared: &str, target: &str) -> String {
        moved(declared, &Version::parse(target).unwrap()).unwrap()
    }

    #[test]
    fn requirements_keep_their_form() {
        assert_eq!(moved_to("1", "2.3.1"), "2");
        assert_eq!(moved_to("0.4", "0.5.2"), "0.5");
        assert_eq!(moved_to("1.2.3", "1.4.0"), "1.4.0");
        assert_eq!(moved_to("^1.2", "2.0.1"), "^2.0");
        assert_eq!(moved_to("~0.4.3", "0.5.1"), "~0.5.1");
        assert_eq!(moved_to("=2.0.0-rc.25", "2.0.0"), "=2.0.0");
        assert_eq!(moved_to("0.0.12", "0.0.16"), "0.0.16");
        assert_eq!(moved_to("1", "2.0.0-beta.1"), "2.0.0-beta.1");
        assert!(moved(">=1, <2", &Version::parse("2.0.0").unwrap()).is_err());
        assert!(moved("1.*", &Version::parse("2.0.0").unwrap()).is_err());
    }
}
