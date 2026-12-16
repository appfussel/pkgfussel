use crate::{detect, manifest};
use pkgfussel_core::config_files::{self, Known};
use pkgfussel_core::{ConfigFile, ConfigFormat, ConfigValue, PackageManager, Result};
use std::path::Path;

const NPMRC: Known = (".npmrc", "Registries, logins and install options", ConfigFormat::Ini);

/// The config files the package manager of `root` reads from the project root.
fn names(root: &Path) -> Result<Vec<Known>> {
    let manifest = manifest::read(root)?;
    let (pm, version) = detect::package_manager(root, &manifest);
    Ok(match pm {
        PackageManager::Npm => vec![NPMRC],
        PackageManager::Pnpm => {
            vec![
                NPMRC,
                ("pnpm-workspace.yaml", "Workspaces, catalogs and, since pnpm 10, settings", ConfigFormat::Yaml),
            ]
        }
        PackageManager::Yarn if detect::yarn_classic(root, version.as_deref()) => {
            vec![(".yarnrc", "Yarn 1 options, e.g. registry and offline mirror", ConfigFormat::YarnClassic), NPMRC]
        }
        PackageManager::Yarn => vec![(".yarnrc.yml", "Registries, logins, the linker and plugins", ConfigFormat::Yaml)],
        PackageManager::Bun => {
            vec![("bunfig.toml", "Registries, scopes and install options", ConfigFormat::Toml), NPMRC]
        }
        PackageManager::Cargo | PackageManager::Composer | PackageManager::Maven | PackageManager::Gradle => Vec::new(),
    })
}

pub fn files(root: &Path) -> Result<Vec<ConfigFile>> {
    config_files::files(root, &names(root)?)
}

pub fn set_value(root: &Path, name: &str, key: &[String], value: Option<&ConfigValue>) -> Result<()> {
    config_files::set_value(root, &names(root)?, name, key, value)
}

pub fn set_comment(root: &Path, name: &str, key: &[String], comment: Option<&str>) -> Result<()> {
    config_files::set_comment(root, &names(root)?, name, key, comment)
}

pub fn save(root: &Path, name: &str, content: Option<&str>) -> Result<()> {
    config_files::save(root, &names(root)?, name, content)
}
