use crate::manifest::Manifest;
use pkgfussel_core::PackageManager;
use std::path::Path;

/// Lockfiles in the order they are checked; a project with several is most likely moving to the first.
const LOCKFILES: &[(&str, PackageManager)] = &[
    ("pnpm-lock.yaml", PackageManager::Pnpm),
    ("yarn.lock", PackageManager::Yarn),
    ("bun.lock", PackageManager::Bun),
    ("bun.lockb", PackageManager::Bun),
    ("package-lock.json", PackageManager::Npm),
    ("npm-shrinkwrap.json", PackageManager::Npm),
];

/// The package manager of the project at `root`, and its version when the project pins one.
/// The `packageManager` field wins over lockfiles; without either it is npm.
pub fn package_manager(root: &Path, manifest: &Manifest) -> (PackageManager, Option<String>) {
    if let Some(found) = manifest.package_manager.as_deref().and_then(parse_field) {
        return found;
    }
    let by_lockfile = LOCKFILES.iter().find(|(file, _)| root.join(file).is_file()).map(|&(_, pm)| pm);
    (by_lockfile.unwrap_or(PackageManager::Npm), None)
}

/// Whether a yarn project uses yarn 1: by the version it pins, otherwise by the lack of a `.yarnrc.yml`.
pub fn yarn_classic(root: &Path, version: Option<&str>) -> bool {
    match version {
        Some(v) => v.starts_with("1."),
        None => !root.join(".yarnrc.yml").is_file(),
    }
}

/// `pnpm@9.1.0+sha512.abc` → pnpm, `9.1.0`.
fn parse_field(field: &str) -> Option<(PackageManager, Option<String>)> {
    let (name, version) = field.trim().split_once('@').unwrap_or((field.trim(), ""));
    let pm = match name {
        "npm" => PackageManager::Npm,
        "pnpm" => PackageManager::Pnpm,
        "yarn" => PackageManager::Yarn,
        "bun" => PackageManager::Bun,
        _ => return None,
    };
    let version = version.split('+').next().unwrap_or_default();
    Some((pm, (!version.is_empty()).then(|| version.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_manager_field() {
        assert_eq!(parse_field("pnpm@9.1.0+sha512.abc"), Some((PackageManager::Pnpm, Some("9.1.0".into()))));
        assert_eq!(parse_field("yarn@4.5.0"), Some((PackageManager::Yarn, Some("4.5.0".into()))));
        assert_eq!(parse_field("bun"), Some((PackageManager::Bun, None)));
        assert_eq!(parse_field("deno@2.0.0"), None);
    }
}
