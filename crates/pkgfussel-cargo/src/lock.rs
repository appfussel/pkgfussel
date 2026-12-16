//! Reading `Cargo.lock`: which version of each crate the project builds with.

use semver::{Version, VersionReq};
use std::path::Path;
use toml_edit::{DocumentMut, Item};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locked {
    pub name: String,
    pub version: String,
    /// `None` for a path dependency or a member of the workspace.
    pub source: Option<String>,
    /// As the lockfile writes them: `name`, `name version` or `name version (source)`.
    pub dependencies: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Lock {
    pub packages: Vec<Locked>,
}

impl Lock {
    /// The lockfile in `dir`; empty when there is none or it cannot be read.
    pub fn read(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("Cargo.lock")).ok().and_then(|t| Self::parse(&t)).unwrap_or_default()
    }

    fn parse(text: &str) -> Option<Self> {
        let doc: DocumentMut = text.parse().ok()?;
        let packages = doc
            .get("package")?
            .as_array_of_tables()?
            .iter()
            .filter_map(|t| {
                let text = |key: &str| t.get(key).and_then(Item::as_str).map(str::to_owned);
                Some(Locked {
                    name: text("name")?,
                    version: text("version")?,
                    source: text("source"),
                    dependencies: t
                        .get("dependencies")
                        .and_then(Item::as_array)
                        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                        .unwrap_or_default(),
                })
            })
            .collect();
        Some(Self { packages })
    }

    /// The package of the workspace member `name` (its own, not a crate of that name from a
    /// registry); `version` tells two local packages of one name apart.
    pub fn member(&self, name: &str, version: Option<&str>) -> Option<&Locked> {
        let local = || self.packages.iter().filter(|p| p.name == name && p.source.is_none());
        local().find(|p| version.is_some_and(|v| p.version == v)).or_else(|| local().next())
    }

    /// The version of the crate `name` that `from` (a member, if known) builds with; `req` picks
    /// one when the lockfile has several.
    pub fn version_of(&self, from: Option<&Locked>, name: &str, req: Option<&str>) -> Option<String> {
        if let Some(from) = from {
            let named: Vec<&str> = from
                .dependencies
                .iter()
                .filter_map(|d| entry(d))
                .filter(|(n, _)| *n == name)
                .filter_map(|(_, v)| v)
                .collect();
            if let Some(v) = pick(named.iter().copied(), req) {
                return Some(v);
            }
            if from.dependencies.iter().any(|d| entry(d).is_some_and(|(n, v)| n == name && v.is_none())) {
                // Only the name: the lockfile holds exactly one version of it.
                return self.packages.iter().find(|p| p.name == name).map(|p| p.version.clone());
            }
        }
        pick(self.packages.iter().filter(|p| p.name == name).map(|p| p.version.as_str()), req)
    }
}

/// Name and version of a dependency entry.
fn entry(text: &str) -> Option<(&str, Option<&str>)> {
    let mut words = text.split_whitespace();
    Some((words.next()?, words.next()))
}

/// The highest of `versions` that `req` allows, or the highest at all when none does.
fn pick<'a>(versions: impl Iterator<Item = &'a str>, req: Option<&str>) -> Option<String> {
    let parsed: Vec<Version> = versions.filter_map(|v| Version::parse(v).ok()).collect();
    let req = req.and_then(|r| VersionReq::parse(r).ok());
    let allowed = parsed.iter().filter(|v| req.as_ref().is_none_or(|r| r.matches(v))).max();
    allowed.or_else(|| parsed.iter().max()).map(Version::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCK: &str = r#"
version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = [
 "rand 0.8.5",
 "serde",
]

[[package]]
name = "rand"
version = "0.8.5"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "rand"
version = "0.9.1"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "serde"
version = "1.0.219"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

    #[test]
    fn versions_from_the_member_entry() {
        let lock = Lock::parse(LOCK).unwrap();
        let app = lock.member("app", Some("0.1.0"));
        assert!(app.is_some());
        assert_eq!(lock.version_of(app, "rand", Some("0.8")).as_deref(), Some("0.8.5"));
        assert_eq!(lock.version_of(app, "serde", Some("1")).as_deref(), Some("1.0.219"));
        // Without a member, the range decides.
        assert_eq!(lock.version_of(None, "rand", Some("0.9")).as_deref(), Some("0.9.1"));
        assert_eq!(lock.version_of(None, "missing", None), None);
    }
}
