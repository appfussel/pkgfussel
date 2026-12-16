//! The version catalogs: `gradle/libs.versions.toml` and those the settings create from files,
//! with libraries, bundles and plugins by alias, and versions written there or taken from their
//! `[versions]`.

use crate::script::{blocks, mask_comments};
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use toml_edit::{DocumentMut, Item, Value};

pub const FILE: &str = "gradle/libs.versions.toml";
/// The catalog Gradle makes of [`FILE`] by itself.
pub const DEFAULT: &str = "libs";

#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub group: String,
    pub name: String,
    pub version: Option<String>,
}

#[derive(Debug, Default)]
pub struct Catalog {
    /// By accessor, e.g. `jackson.databind` for `jackson-databind`.
    pub libraries: HashMap<String, Library>,
    pub bundles: HashMap<String, Vec<String>>,
    /// Plugin id and version by accessor.
    pub plugins: HashMap<String, (String, Option<String>)>,
}

/// `jackson-databind`, `jackson_databind` and `jackson.databind` are all `libs.jackson.databind`.
pub fn accessor(alias: &str) -> String {
    alias.replace(['-', '_'], ".")
}

fn text(value: Option<&Item>) -> Option<String> {
    value?.as_str().map(str::to_owned)
}

/// A version: written out, `{ ref = … }`, or one of `strictly`, `require` and `prefer`.
fn version(item: Option<&Item>, versions: &HashMap<String, String>) -> Option<String> {
    let item = item?;
    if let Some(v) = item.as_str() {
        return Some(v.to_owned());
    }
    let table = item.as_table_like()?;
    if let Some(r) = table.get("ref").and_then(Item::as_str) {
        return versions.get(r).cloned();
    }
    ["strictly", "require", "prefer"].iter().find_map(|k| table.get(k).and_then(Item::as_str)).map(str::to_owned)
}

fn table_versions(doc: &DocumentMut) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(table) = doc.get("versions").and_then(Item::as_table_like) {
        for (key, item) in table.iter() {
            if let Some(v) = version(Some(item), &HashMap::new()) {
                out.insert(key.to_owned(), v);
            }
        }
    }
    out
}

/// `version.ref = "x"` is a dotted key: `version` is a table then.
fn entry_version(table: &dyn toml_edit::TableLike, versions: &HashMap<String, String>) -> Option<String> {
    version(table.get("version"), versions)
}

pub fn parse(text_: &str) -> Catalog {
    let Ok(doc) = text_.parse::<DocumentMut>() else { return Catalog::default() };
    let versions = table_versions(&doc);
    let mut catalog = Catalog::default();
    if let Some(table) = doc.get("libraries").and_then(Item::as_table_like) {
        for (alias, item) in table.iter() {
            let library = if let Some(s) = item.as_str() {
                let mut parts = s.split(':');
                let (Some(group), Some(name)) = (parts.next(), parts.next()) else { continue };
                Library { group: group.into(), name: name.into(), version: parts.next().map(str::to_owned) }
            } else if let Some(t) = item.as_table_like() {
                let (group, name) = match text(t.get("module")) {
                    Some(module) => match module.split_once(':') {
                        Some((g, n)) => (g.to_owned(), n.to_owned()),
                        None => continue,
                    },
                    None => match (text(t.get("group")), text(t.get("name"))) {
                        (Some(g), Some(n)) => (g, n),
                        _ => continue,
                    },
                };
                Library { group, name, version: entry_version(t, &versions) }
            } else {
                continue;
            };
            catalog.libraries.insert(accessor(alias), library);
        }
    }
    if let Some(table) = doc.get("bundles").and_then(Item::as_table_like) {
        for (name, item) in table.iter() {
            let aliases =
                item.as_array().map(|a| a.iter().filter_map(Value::as_str).map(accessor).collect()).unwrap_or_default();
            catalog.bundles.insert(accessor(name), aliases);
        }
    }
    if let Some(table) = doc.get("plugins").and_then(Item::as_table_like) {
        for (alias, item) in table.iter() {
            let plugin = if let Some(s) = item.as_str() {
                let (id, v) = s.split_once(':').map_or((s, None), |(i, v)| (i, Some(v.to_owned())));
                (id.to_owned(), v)
            } else if let Some(t) = item.as_table_like() {
                let Some(id) = text(t.get("id")) else { continue };
                (id, entry_version(t, &versions))
            } else {
                continue;
            };
            catalog.plugins.insert(accessor(alias), plugin);
        }
    }
    catalog
}

static CREATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:create\s*\(\s*["'](\w+)["']\s*\)|\b(\w+))\s*\{[^{}]*?\bfrom\s*\(?\s*files\s*\(\s*["']([^"']+)["']"#,
    )
    .unwrap()
});

/// Every catalog of the build with its file: [`DEFAULT`] when the file is there, and those the
/// settings create in `versionCatalogs { }` from a file. Catalogs published as a module or
/// written out in the settings are left out.
pub fn files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    if root.join(FILE).is_file() {
        out.push((DEFAULT.to_owned(), root.join(FILE)));
    }
    let settings = crate::project::first(root, &crate::project::SETTINGS)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| mask_comments(&t))
        .unwrap_or_default();
    for (_, inner) in blocks(&settings, "versionCatalogs") {
        for c in CREATE.captures_iter(inner) {
            let Some(name) = c.get(1).or_else(|| c.get(2)) else { continue };
            let file = root.join(&c[3]);
            out.retain(|(n, _)| n != name.as_str());
            if file.is_file() {
                out.push((name.as_str().to_owned(), file));
            }
        }
    }
    out
}

/// The key of `alias` in the catalog `name`: the alias alone in [`DEFAULT`], `name:alias` in others.
pub fn key(name: &str, alias: &str) -> String {
    if name == DEFAULT { alias.to_owned() } else { format!("{name}:{alias}") }
}

/// What a script writes for the library with `key`, e.g. `libs.ktor.client` or `tools.detekt`.
pub fn reference(key: &str) -> String {
    match key.split_once(':') {
        Some((name, alias)) => format!("{name}.{}", accessor(alias)),
        None => format!("{DEFAULT}.{}", accessor(key)),
    }
}

/// The file of the catalog `key` belongs to, and the alias in it.
pub fn file_of<'k>(root: &Path, key: &'k str) -> Option<(PathBuf, &'k str)> {
    let (name, alias) = key.split_once(':').unwrap_or((DEFAULT, key));
    files(root).into_iter().find(|(n, _)| n == name).map(|(_, f)| (f, alias))
}

/// All catalogs of the build in one, keyed by [`key`].
pub fn load(root: &Path) -> Catalog {
    let mut all = Catalog::default();
    for (name, file) in files(root) {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let c = parse(&text);
        let k = |alias: &str| key(&name, alias);
        all.libraries.extend(c.libraries.into_iter().map(|(a, l)| (k(&a), l)));
        all.bundles.extend(c.bundles.into_iter().map(|(a, members)| (k(&a), members.iter().map(|m| k(m)).collect())));
        all.plugins.extend(c.plugins.into_iter().map(|(a, p)| (k(&a), p)));
    }
    all
}

/// The key a script's accessor `catalog.path` stands for, with `bundles.` or `plugins.` taken off
/// and saying which it was.
pub fn parse_accessor(catalog: &str, path: &str) -> (String, Kind) {
    let path = path.trim_end_matches('.');
    let (kind, alias) = match (path.strip_prefix("bundles."), path.strip_prefix("plugins.")) {
        (Some(a), _) => (Kind::Bundle, a),
        (_, Some(a)) => (Kind::Plugin, a),
        _ => (Kind::Library, path),
    };
    (key(catalog, alias), kind)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Library,
    Bundle,
    Plugin,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_the_settings_create() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("gradle")).unwrap();
        for f in ["gradle/libs.versions.toml", "gradle/tools.versions.toml", "other.toml"] {
            std::fs::write(root.join(f), "").unwrap();
        }
        std::fs::write(
            root.join("settings.gradle"),
            "dependencyResolutionManagement {\n    versionCatalogs {\n        tools {\n            \
             from(files('gradle/tools.versions.toml'))\n        }\n        // gone { from(files('x.toml')) }\n        \
             create('libs') { from(files(\"other.toml\")) }\n        spring { from('org.demo:catalog:1.0') }\n    }\n}\n",
        )
        .unwrap();
        let names: Vec<(String, PathBuf)> = files(root);
        assert_eq!(
            names,
            [
                ("tools".to_owned(), root.join("gradle/tools.versions.toml")),
                ("libs".to_owned(), root.join("other.toml"))
            ]
        );
        assert_eq!(reference("tools:detekt.cli"), "tools.detekt.cli");
        assert_eq!(reference("ktor.client"), "libs.ktor.client");
    }

    #[test]
    fn libraries_bundles_and_plugins() {
        let c = parse(
            r#"
[versions]
jackson = "2.18.0"
kotlin = { strictly = "2.2.21" }

[libraries]
guava = "com.google.guava:guava:33.3.1-jre"
jackson-databind = { module = "com.fasterxml.jackson.core:jackson-databind", version.ref = "jackson" }
jackson_annotations = { group = "com.fasterxml.jackson.core", name = "jackson-annotations", version = { ref = "jackson" } }
junit-jupiter = { module = "org.junit.jupiter:junit-jupiter" }

[bundles]
jackson = ["jackson-databind", "jackson_annotations"]

[plugins]
kotlin-jvm = { id = "org.jetbrains.kotlin.jvm", version.ref = "kotlin" }
ksp = "com.google.devtools.ksp:2.2.21-2.0.4"
"#,
        );
        let lib = |a: &str| c.libraries.get(a).map(|l| (l.group.as_str(), l.name.as_str(), l.version.as_deref()));
        assert_eq!(lib("guava"), Some(("com.google.guava", "guava", Some("33.3.1-jre"))));
        assert_eq!(lib("jackson.databind"), Some(("com.fasterxml.jackson.core", "jackson-databind", Some("2.18.0"))));
        assert_eq!(lib("jackson.annotations").unwrap().2, Some("2.18.0"));
        assert_eq!(lib("junit.jupiter").unwrap().2, None);
        assert_eq!(c.bundles["jackson"], ["jackson.databind", "jackson.annotations"]);
        assert_eq!(c.plugins["kotlin.jvm"], ("org.jetbrains.kotlin.jvm".into(), Some("2.2.21".into())));
        assert_eq!(c.plugins["ksp"].1.as_deref(), Some("2.2.21-2.0.4"));
    }
}
