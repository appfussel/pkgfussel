use pkgfussel_core::{Error, Result};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// The parts of a package.json the app reads.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Manifest {
    pub name: Option<String>,
    pub package_manager: Option<String>,
    pub workspaces: Option<Workspaces>,
    pub dependencies: BTreeMap<String, Value>,
    pub dev_dependencies: BTreeMap<String, Value>,
    pub peer_dependencies: BTreeMap<String, Value>,
    pub optional_dependencies: BTreeMap<String, Value>,
    pub overrides: BTreeMap<String, Value>,
    pub resolutions: BTreeMap<String, Value>,
    pub pnpm: Option<PnpmField>,
}

/// The `pnpm` field of package.json.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PnpmField {
    pub overrides: BTreeMap<String, Value>,
}

/// `workspaces` as a list of globs, or as `{ "packages": [...] }` (yarn).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Workspaces {
    List(Vec<String>),
    Object {
        #[serde(default)]
        packages: Vec<String>,
    },
}

impl Workspaces {
    pub fn patterns(&self) -> &[String] {
        match self {
            Self::List(patterns) | Self::Object { packages: patterns } => patterns,
        }
    }
}

/// The package.json in `dir`, or `None` when there is none.
pub fn read_optional(dir: &Path) -> Result<Option<Manifest>> {
    let path = dir.join("package.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    serde_json::from_str(&text).map(Some).map_err(|e| Error::invalid(format!("{}: {e}", path.display())))
}

/// The package.json in `dir`.
pub fn read(dir: &Path) -> Result<Manifest> {
    read_optional(dir)?.ok_or_else(|| Error::not_found(format!("no package.json in {}", dir.display())))
}
