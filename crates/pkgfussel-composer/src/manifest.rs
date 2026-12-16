//! Reading `composer.json`, `composer.lock` and what Composer installed into `vendor`.

use pkgfussel_core::{Error, Result};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub require: BTreeMap<String, String>,
    #[serde(rename = "require-dev")]
    pub require_dev: BTreeMap<String, String>,
    pub repositories: Repositories,
    #[serde(rename = "minimum-stability")]
    pub minimum_stability: Option<String>,
    #[serde(rename = "prefer-stable")]
    pub prefer_stable: bool,
}

/// A list or, in older manifests, an object of repositories.
#[derive(Debug, Default, Deserialize)]
#[serde(untagged)]
pub enum Repositories {
    #[default]
    None,
    List(Vec<Value>),
    Named(BTreeMap<String, Value>),
}

impl Repositories {
    /// Whether packagist.org is turned off, with `{"packagist.org": false}`.
    pub fn packagist_off(&self) -> bool {
        let off = |key: &str, v: &Value| matches!(key, "packagist.org" | "packagist") && v == &Value::Bool(false);
        match self {
            Self::None => false,
            Self::List(list) => list.iter().filter_map(Value::as_object).any(|o| o.iter().any(|(k, v)| off(k, v))),
            Self::Named(named) => named.iter().any(|(k, v)| off(k, v)),
        }
    }

    /// The repositories as type and URL.
    pub fn all(&self) -> Vec<(String, String)> {
        let values: Vec<&Value> = match self {
            Self::None => Vec::new(),
            Self::List(list) => list.iter().collect(),
            Self::Named(named) => named.values().collect(),
        };
        values
            .into_iter()
            .filter_map(|v| {
                let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
                Some((text("type")?, text("url").unwrap_or_default()))
            })
            .collect()
    }
}

pub fn read(dir: &Path) -> Result<Manifest> {
    let path = dir.join("composer.json");
    let text = std::fs::read_to_string(&path)?;
    serde_json::from_str(&text).map_err(|e| Error::invalid(format!("{} cannot be read: {e}", path.display())))
}

/// A package as the lockfile or `installed.json` has it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Locked {
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    pub source: Option<Place>,
    pub dist: Option<Place>,
    pub require: BTreeMap<String, String>,
    /// Names it stands in for, e.g. a polyfill a framework ships itself.
    pub replace: BTreeMap<String, String>,
    pub provide: BTreeMap<String, String>,
    /// Relative to `vendor/composer`.
    #[serde(rename = "install-path")]
    pub install_path: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Place {
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct LockFile {
    packages: Vec<Locked>,
    #[serde(rename = "packages-dev")]
    packages_dev: Vec<Locked>,
}

/// The packages `composer.lock` pins, dev ones included.
pub fn lock(dir: &Path) -> Vec<Locked> {
    std::fs::read_to_string(dir.join("composer.lock"))
        .ok()
        .and_then(|t| serde_json::from_str::<LockFile>(&t).ok())
        .map(|l| l.packages.into_iter().chain(l.packages_dev).collect())
        .unwrap_or_default()
}

/// Composer 2 writes an object with the list, Composer 1 the list alone.
#[derive(Deserialize)]
#[serde(untagged)]
enum InstalledFile {
    Packages { packages: Vec<Locked> },
    List(Vec<Locked>),
}

/// What Composer installed into `vendor`; nothing when it has not run yet.
pub struct Installed {
    pub packages: Vec<Locked>,
}

impl Installed {
    pub fn read(dir: &Path) -> Self {
        let installed = std::fs::read_to_string(dir.join("vendor/composer/installed.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<InstalledFile>(&t).ok());
        let packages = match installed {
            Some(InstalledFile::Packages { packages } | InstalledFile::List(packages)) => packages,
            None => Vec::new(),
        };
        Self { packages }
    }

    pub fn get(&self, name: &str) -> Option<&Locked> {
        self.packages.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }
}

/// PHP itself, its extensions and libraries, and Composer's APIs: required, but no packages.
pub fn is_platform(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name == "php"
        || name.starts_with("php-")
        || name.starts_with("ext-")
        || name.starts_with("lib-")
        || matches!(name.as_str(), "hhvm" | "composer" | "composer-plugin-api" | "composer-runtime-api")
}
