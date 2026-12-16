use crate::manifest;
use pkgfussel_core::{Error, Package, Result, Section, Source};
use serde::Deserialize;
use std::path::Path;

/// The dependencies the package.json in `dir` declares, sorted by section and name, with the
/// versions installed in the project at `root`.
pub fn list(dir: &Path, root: &Path) -> Result<Vec<Package>> {
    if uses_pnp(dir, root) {
        return Err(Error::unsupported(
            "This project uses Yarn Plug'n'Play, which pkgfussel does not support yet. \
             Set `nodeLinker: node-modules` in .yarnrc.yml to use it here.",
        ));
    }
    let manifest = manifest::read(dir)?;
    let sections = [
        (Section::Dependencies, &manifest.dependencies),
        (Section::DevDependencies, &manifest.dev_dependencies),
        (Section::PeerDependencies, &manifest.peer_dependencies),
        (Section::OptionalDependencies, &manifest.optional_dependencies),
    ];
    let mut packages = Vec::new();
    for (section, deps) in sections {
        for (name, declared) in deps {
            // Anything else is a broken manifest; npm ignores it too.
            let Some(declared) = declared.as_str() else { continue };
            let found = installed(dir, root, name).unwrap_or_default();
            packages.push(Package {
                name: name.clone(),
                section,
                declared: declared.to_owned(),
                source: source(name, declared),
                installed: found.version,
                description: found.description.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty()),
                platforms: Vec::new(),
            });
        }
    }
    if dunce::canonicalize(dir).ok() == dunce::canonicalize(root).ok() {
        for (key, version) in overrides(root, &manifest) {
            let target = key.clone();
            let name = overridden(&key);
            let found = installed(dir, root, name).unwrap_or_default();
            packages.push(Package {
                name: name.to_owned(),
                section: Section::Overrides,
                declared: version,
                source: Source::Override { target },
                installed: found.version,
                description: found.description.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty()),
                platforms: Vec::new(),
            });
        }
    }
    Ok(packages)
}

/// The package an override key is for: the last of `a>b` (npm, pnpm) or `a/b` (yarn), without
/// `**/` and a `@range`; a scope stays part of the name.
fn overridden(key: &str) -> &str {
    let last = key.rsplit('>').next().unwrap_or(key).trim();
    let last = last.strip_prefix("**/").unwrap_or(last);
    let parts: Vec<&str> = last.split('/').collect();
    let start = match parts.len() {
        0 | 1 => 0,
        n if parts[n - 2].starts_with('@') => last.len() - parts[n - 1].len() - parts[n - 2].len() - 1,
        n => last.len() - parts[n - 1].len(),
    };
    let name = &last[start..];
    match name.rfind('@').filter(|&at| at > 0) {
        Some(at) => &name[..at],
        None => name,
    }
}

/// Every override of the project: npm's and bun's `overrides` (nested ones as `a>b`, `.` is the
/// package itself), yarn's and bun's `resolutions`, pnpm's in package.json and pnpm-workspace.yaml.
fn overrides(root: &Path, manifest: &manifest::Manifest) -> Vec<(String, String)> {
    fn nested(
        prefix: &str,
        map: &std::collections::BTreeMap<String, serde_json::Value>,
        out: &mut Vec<(String, String)>,
    ) {
        for (key, value) in map {
            let key = if key == "." {
                prefix.to_owned()
            } else if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}>{key}")
            };
            match value {
                serde_json::Value::String(v) => out.push((key, v.clone())),
                serde_json::Value::Object(o) => {
                    let inner: std::collections::BTreeMap<String, serde_json::Value> = o.clone().into_iter().collect();
                    nested(&key, &inner, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    nested("", &manifest.overrides, &mut out);
    nested("", &manifest.resolutions, &mut out);
    if let Some(pnpm) = &manifest.pnpm {
        nested("", &pnpm.overrides, &mut out);
    }
    out.extend(crate::workspaces::pnpm_overrides(root));
    out
}

/// Version and description of `name` as Node's module resolution finds it from `dir`: the first
/// `node_modules/<name>` in `dir` or a folder above it. Works through pnpm's symlinks.
/// Unlike Node it stops at the project `root`, so a project inside another one does not
/// show the outer one's packages as its own.
fn installed(dir: &Path, root: &Path, name: &str) -> Option<Installed> {
    let folder = resolve(dir, root, name)?;
    let text = std::fs::read_to_string(folder.join("package.json")).ok()?;
    serde_json::from_str(&text).ok()
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Installed {
    version: Option<String>,
    description: Option<String>,
}

/// The folder of `name` as Node's module resolution finds it from `dir`, without symlinks.
/// Stops at `root` like [`installed`].
pub fn resolve(dir: &Path, root: &Path, name: &str) -> Option<std::path::PathBuf> {
    let folder = within(dir, root)
        .filter(|d| d.file_name().is_none_or(|n| n != "node_modules"))
        .map(|d| d.join("node_modules").join(name))
        .find(|p| p.join("package.json").is_file())?;
    dunce::canonicalize(folder).ok()
}

/// Where the dependency `name` comes from, by how it is written.
pub fn source(name: &str, declared: &str) -> Source {
    let d = declared.trim();
    if d.starts_with("workspace:") {
        Source::Workspace
    } else if let Some(catalog) = d.strip_prefix("catalog:") {
        Source::Catalog { catalog: catalog.trim().to_owned() }
    } else if let Some(alias) = d.strip_prefix("npm:") {
        // `npm:@scope/name@^1`: the `@` of the scope is not the separator.
        match alias.rfind('@').filter(|&at| at > 0) {
            Some(at) => Source::Registry { name: alias[..at].to_owned(), range: alias[at + 1..].to_owned() },
            None => Source::Registry { name: alias.to_owned(), range: String::new() },
        }
    } else if ["file:", "link:", "portal:", "./", "../", "/", "~/"].iter().any(|p| d.starts_with(p)) {
        Source::Local
    } else if ["git+", "git:", "git@", "github:", "gitlab:", "bitbucket:", "gist:"].iter().any(|p| d.starts_with(p)) {
        Source::Git
    } else if d.starts_with("http://") || d.starts_with("https://") {
        Source::Url
    } else if !d.starts_with('@') && d.contains('/') {
        // GitHub shorthand, `user/repo#ref`; a version range never has a slash.
        Source::Git
    } else {
        Source::Registry { name: name.to_owned(), range: d.to_owned() }
    }
}

/// `dir` and the folders above it, up to and including `root`.
fn within<'a>(dir: &'a Path, root: &'a Path) -> impl Iterator<Item = &'a Path> {
    dir.ancestors().take_while(move |d| d.starts_with(root))
}

/// Whether Yarn installs this project with Plug'n'Play: a `.pnp.cjs` next to it or above, or a
/// Yarn 2+ project (`.yarnrc.yml` next to `yarn.lock`) that does not ask for node_modules.
fn uses_pnp(dir: &Path, root: &Path) -> bool {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    struct YarnRc {
        node_linker: Option<String>,
    }
    within(dir, root).any(|d| {
        if d.join(".pnp.cjs").is_file() || d.join(".pnp.js").is_file() {
            return true;
        }
        if !d.join("yarn.lock").is_file() {
            return false;
        }
        let Ok(text) = std::fs::read_to_string(d.join(".yarnrc.yml")) else { return false };
        let rc: YarnRc = serde_saphyr::from_str::<Option<YarnRc>>(&text).ok().flatten().unwrap_or_default();
        rc.node_linker.is_none_or(|linker| linker == "pnp")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_keys() {
        for (key, name) in [
            ("lodash", "lodash"),
            ("foo>bar", "bar"),
            ("foo@1>@scope/bar@^2", "@scope/bar"),
            ("**/minimatch", "minimatch"),
            ("a/@scope/b", "@scope/b"),
            ("@scope/a/b", "b"),
            ("tar@<7", "tar"),
        ] {
            assert_eq!(overridden(key), name, "{key}");
        }
    }

    #[test]
    fn overrides_of_every_manager() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"overrides": {"foo": {".": "1.0.0", "bar": "2.0.0"}, "tar": "8.0.2"},
                "resolutions": {"**/glob": "14.0.6"}, "pnpm": {"overrides": {"a>b": "3"}}}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("pnpm-workspace.yaml"), "overrides:\n  minimatch: 11.0.8\n").unwrap();
        let found: Vec<_> = list(dir.path(), dir.path())
            .unwrap()
            .into_iter()
            .filter(|p| p.section == Section::Overrides)
            .map(|p| (p.name, p.declared))
            .collect();
        let expected = [
            ("foo", "1.0.0"),
            ("bar", "2.0.0"),
            ("tar", "8.0.2"),
            ("glob", "14.0.6"),
            ("b", "3"),
            ("minimatch", "11.0.8"),
        ];
        assert_eq!(found, expected.map(|(n, v)| (n.to_owned(), v.to_owned())));
    }

    fn registry(name: &str, range: &str) -> Source {
        Source::Registry { name: name.into(), range: range.into() }
    }

    #[test]
    fn sources() {
        assert_eq!(source("dep", "^1.2.3"), registry("dep", "^1.2.3"));
        assert_eq!(source("dep", "latest"), registry("dep", "latest"));
        assert_eq!(source("dep", "npm:lodash@^4.17.0"), registry("lodash", "^4.17.0"));
        assert_eq!(source("dep", "npm:@scope/pkg@~2.0.0"), registry("@scope/pkg", "~2.0.0"));
        assert_eq!(source("dep", "npm:@scope/pkg"), registry("@scope/pkg", ""));
        assert_eq!(source("dep", "workspace:*"), Source::Workspace);
        assert_eq!(source("dep", "catalog:"), Source::Catalog { catalog: String::new() });
        assert_eq!(source("dep", "catalog:react18"), Source::Catalog { catalog: "react18".into() });
        assert_eq!(source("dep", "file:../lib"), Source::Local);
        assert_eq!(source("dep", "../lib"), Source::Local);
        assert_eq!(source("dep", "git+https://github.com/a/b.git"), Source::Git);
        assert_eq!(source("dep", "github:a/b"), Source::Git);
        assert_eq!(source("dep", "a/b#main"), Source::Git);
        assert_eq!(source("dep", "https://example.com/x.tgz"), Source::Url);
    }
}
