//! What Composer runs to change the packages of a project.

use crate::manifest::{self, Manifest};
use crate::version::{Constraint, Version};
use pkgfussel_core::{Change, Command, Error, Result, Section, Step, Workspace};
use std::path::Path;

/// Without questions, and without progress bars, which the console shows line by line.
fn composer(dir: &Path, command: &str) -> Command {
    Command::new("composer", dir).args([command, "--no-interaction", "--no-progress"])
}

fn dev_flag(section: Section) -> Result<Option<&'static str>> {
    match section {
        Section::Dependencies => Ok(None),
        Section::DevDependencies => Ok(Some("--dev")),
        _ => Err(Error::invalid("Composer knows only require and require-dev")),
    }
}

/// The constraint of `name` in `section`, when it comes from Packagist.
fn constraint<'a>(manifest: &'a Manifest, name: &str, section: Section) -> Result<&'a str> {
    let declared = required(manifest, name, section)?;
    if manifest::is_platform(name) {
        return Err(Error::invalid(format!("{name} is provided by the platform; change its constraint instead")));
    }
    if declared.trim().starts_with("dev-") {
        return Err(Error::invalid(format!("{name} follows the branch {declared}")));
    }
    Ok(declared)
}

fn plain(version: &str) -> &str {
    let version = version.trim();
    version.strip_prefix(['v', 'V']).unwrap_or(version)
}

/// Constraints that do not allow the new version move first, in their own form and without
/// installing; one `composer update` then sets every package to its version.
pub fn change_steps(workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
    let dir = Path::new(&workspace.dir);
    let manifest = manifest::read(dir)?;
    let mut updates = Vec::new();
    let mut requires: Vec<(Section, Vec<String>)> = Vec::new();
    for change in changes {
        let declared = constraint(&manifest, &change.name, change.section)?;
        let target = Version::parse(&change.version)
            .ok_or_else(|| Error::invalid(format!("{} is not a version", change.version)))?;
        let version = plain(&change.version);
        updates.push(format!("{}:{version}", change.name));
        if Constraint::parse(declared).is_some_and(|c| c.matches(&target)) {
            continue;
        }
        let spec = format!("{}:{}", change.name, moved(declared, version, &target)?);
        match requires.iter_mut().find(|(s, _)| *s == change.section) {
            Some((_, specs)) => specs.push(spec),
            None => requires.push((change.section, vec![spec])),
        }
    }
    let mut steps = Vec::new();
    for (section, specs) in requires {
        let command = composer(dir, "require").args(specs).args(dev_flag(section)?).arg("--no-update");
        steps.push(Step::Run(command));
    }
    if !updates.is_empty() {
        steps.push(Step::Run(composer(dir, "update").args(updates).arg("--with-dependencies")));
    }
    Ok(steps)
}

/// `composer require` sets the constraint and installs what it allows.
pub fn range_steps(workspace: &Workspace, name: &str, section: Section, range: &str) -> Result<Vec<Step>> {
    let dir = Path::new(&workspace.dir);
    let manifest = manifest::read(dir)?;
    let range = checked(range)?;
    let declared = required(&manifest, name, section)?;
    if declared.trim().starts_with("dev-") {
        return Err(Error::invalid(format!("{name} follows the branch {declared}")));
    }
    require(dir, name, section, range)
}

pub fn add_steps(workspace: &Workspace, name: &str, section: Section, range: &str) -> Result<Vec<Step>> {
    let valid = name.split_once('/').is_some_and(|(vendor, package)| {
        let part = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        part(vendor) && part(package)
    });
    if !valid {
        return Err(Error::invalid(format!("\"{name}\" is no package name; Packagist's look like vendor/package")));
    }
    require(Path::new(&workspace.dir), name, section, checked(range)?)
}

fn require(dir: &Path, name: &str, section: Section, range: &str) -> Result<Vec<Step>> {
    let command = composer(dir, "require").arg(format!("{name}:{range}")).args(dev_flag(section)?);
    Ok(vec![Step::Run(command.arg("--with-dependencies"))])
}

fn checked(range: &str) -> Result<&str> {
    let range = range.trim();
    Constraint::parse(range).ok_or_else(|| Error::invalid(format!("\"{range}\" is no constraint Composer reads")))?;
    Ok(range)
}

/// The constraint of `name` in `section`, platform packages included.
fn required<'a>(manifest: &'a Manifest, name: &str, section: Section) -> Result<&'a str> {
    let required = match section {
        Section::DevDependencies => &manifest.require_dev,
        _ => &manifest.require,
    };
    required
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, c)| c.as_str())
        .ok_or_else(|| Error::not_found(format!("{name} is not required here")))
}

/// `composer remove` once for `require` and once for `require-dev`.
pub fn remove_steps(workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
    let dir = Path::new(&workspace.dir);
    let manifest = manifest::read(dir)?;
    let has =
        |map: &std::collections::BTreeMap<String, String>, name: &str| map.keys().any(|n| n.eq_ignore_ascii_case(name));
    let mut runtime = Vec::new();
    let mut dev = Vec::new();
    for name in names {
        let (in_runtime, in_dev) = (has(&manifest.require, name), has(&manifest.require_dev, name));
        if !in_runtime && !in_dev {
            return Err(Error::not_found(format!("{name} is not required by {}", workspace.name)));
        }
        if in_runtime {
            runtime.push(name.clone());
        }
        if in_dev {
            dev.push(name.clone());
        }
    }
    let mut steps = Vec::new();
    if !runtime.is_empty() {
        steps.push(Step::Run(composer(dir, "remove").args(runtime)));
    }
    if !dev.is_empty() {
        steps.push(Step::Run(composer(dir, "remove").args(dev).arg("--dev")));
    }
    Ok(steps)
}

/// `declared` moved to `version`, in the same form and with as many parts.
fn moved(declared: &str, version: &str, target: &Version) -> Result<String> {
    let declared = declared.trim();
    let complex = declared.is_empty() || declared.contains([',', '|', ' ', '*', '<', '>', 'x', 'X', '@', '!']);
    if complex {
        return Err(Error::invalid(format!(
            "\"{declared}\" cannot simply move to {version}; change the constraint instead"
        )));
    }
    let (op, rest) = match declared.strip_prefix("==") {
        Some(rest) => ("==", rest),
        None => match declared.chars().next() {
            Some(c @ ('=' | '~' | '^')) => (&declared[..c.len_utf8()], &declared[1..]),
            _ => ("", declared),
        },
    };
    let parts = plain(rest).split(['-', '+']).next().unwrap_or("").split('.').count().clamp(1, 4);
    // A bare or `=` constraint is exact, and so is one on a pre-release: those take the whole version.
    let whole = op.is_empty() || op.starts_with('=') || !target.is_stable() || parts >= 3;
    let text = if whole {
        version.to_owned()
    } else {
        target.parts[..parts].iter().map(u64::to_string).collect::<Vec<_>>().join(".")
    };
    Ok(format!("{op}{text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved_to(declared: &str, target: &str) -> String {
        moved(declared, plain(target), &Version::parse(target).unwrap()).unwrap()
    }

    #[test]
    fn constraints_keep_their_form() {
        assert_eq!(moved_to("^3.0", "4.1.2"), "^4.1");
        assert_eq!(moved_to("^3", "v4.1.2"), "^4");
        assert_eq!(moved_to("~1.2", "2.0.1"), "~2.0");
        assert_eq!(moved_to("~1.2.3", "1.3.0"), "~1.3.0");
        assert_eq!(moved_to("1.2.3", "v1.4.0"), "1.4.0");
        assert_eq!(moved_to("^0.3", "0.4.2"), "^0.4");
        assert_eq!(moved_to("^3.0", "4.0.0-beta2"), "^4.0.0-beta2");
        assert!(moved("^7.4 || ^8.0", "9.0.0", &Version::parse("9.0.0").unwrap()).is_err());
        assert!(moved("3.*", "4.0.0", &Version::parse("4.0.0").unwrap()).is_err());
        assert!(moved(">=1.0", "2.0.0", &Version::parse("2.0.0").unwrap()).is_err());
    }
}
