//! The dependencies and plugins of one project of a build.

use crate::cache;
use crate::catalog::{self, Catalog, Library};
use crate::project;
use crate::script::{Notation, PluginNotation, Script, interpolate};
use pkgfussel_core::{Package, Result, Section, Source, Workspace};
use pkgfussel_maven::pom::Model;
use std::collections::HashMap;
use std::path::Path;

/// Where a configuration puts a dependency.
pub fn section(configuration: &str) -> Section {
    let lower = configuration.to_ascii_lowercase();
    if ["classpath", "annotationprocessor", "corelibrarydesugaring"].contains(&lower.as_str())
        || lower.ends_with("annotationprocessor")
        || lower.starts_with("kapt")
        || lower.starts_with("ksp")
    {
        Section::BuildDependencies
    } else if lower.contains("test") || lower == "developmentonly" {
        Section::DevDependencies
    } else if lower.ends_with("compileonly") || lower.ends_with("compileonlyapi") || lower.starts_with("provided") {
        Section::PeerDependencies
    } else {
        Section::Dependencies
    }
}

/// The artifact Gradle resolves a plugin id through: its marker.
pub fn marker(id: &str) -> String {
    format!("{id}:{id}.gradle.plugin")
}

const KOTLIN_GROUP: &str = "org.jetbrains.kotlin";
pub const CATALOG_SOURCE: &str = "libs.versions.toml";

struct Context {
    catalog: Catalog,
    variables: HashMap<String, String>,
    /// Versions the platforms (BOMs) set, by `group:name`, with the platform that sets each.
    managed: HashMap<String, (String, String)>,
    kotlin: Option<String>,
    /// Plugins the settings give a version, in `pluginManagement` or their own `plugins { }`.
    settings_plugins: Vec<(String, String)>,
    /// The plugins the settings apply themselves.
    settings_applied: Vec<String>,
    /// The file name of each catalog, by name.
    catalog_files: HashMap<String, String>,
}

impl Context {
    fn plugin(&self, notation: &PluginNotation) -> Option<(String, Option<String>)> {
        match notation {
            PluginNotation::Id { id, version } => {
                Some((id.clone(), version.as_deref().map(|v| interpolate(v, &self.variables))))
            }
            PluginNotation::Catalog(alias) => self.catalog.plugins.get(&catalog::accessor(alias)).cloned(),
        }
    }

    /// A module with its version, or the one a platform or the Kotlin plugin sets; `catalog` is
    /// the key of a catalog's library it comes from.
    fn module(&self, group: &str, name: &str, version: Option<String>, catalog: Option<&str>) -> (String, Source) {
        let key = format!("{group}:{name}");
        match version {
            Some(v) if let Some(from) = catalog => {
                let named = from.split_once(':').map_or(catalog::DEFAULT, |(n, _)| n);
                let file = self.catalog_files.get(named).cloned().unwrap_or_else(|| CATALOG_SOURCE.to_owned());
                (v, Source::Catalog { catalog: file })
            }
            Some(v) => (v.clone(), Source::Registry { name: key, range: v }),
            None => match self.managed.get(&key) {
                Some((v, by)) => (v.clone(), Source::Catalog { catalog: by.clone() }),
                None if group == KOTLIN_GROUP && self.kotlin.is_some() => (
                    self.kotlin.clone().unwrap_or_default(),
                    Source::Catalog { catalog: "the Kotlin plugin".to_owned() },
                ),
                None => (String::new(), Source::Catalog { catalog: String::new() }),
            },
        }
    }
}

/// Every managed version of the BOM `group:name:version`, as far as its pom is on disk.
fn bom(group: &str, name: &str, version: &str, into: &mut HashMap<String, (String, String)>) {
    let Some(pom) = cache::pom(group, name, version) else { return };
    let by = format!("{group}:{name}");
    for (dep, _) in Model::of_with(pom, cache::pom).managed() {
        if let Some(v) = dep.version {
            into.entry(format!("{}:{}", dep.group, dep.artifact)).or_insert((v, by.clone()));
        }
    }
}

/// The project's scripts, and what they set: variables, the catalog, platforms, Kotlin's version.
fn context(dir: &Path) -> (Context, Script, Option<Script>) {
    let root = project::root_of(dir);
    let script = project::build_with_conventions(dir);
    let root_script = if root == dir { None } else { Some(project::build(&root)) };
    let mut variables = project::properties(&root);
    variables.extend(root_script.iter().flat_map(|s| s.variables.clone()));
    variables.extend(project::properties(dir));
    variables.extend(script.variables.clone());
    let mut cx = Context {
        catalog: catalog::load(&root),
        variables,
        managed: HashMap::new(),
        kotlin: None,
        settings_plugins: Vec::new(),
        settings_applied: Vec::new(),
        catalog_files: catalog::files(&root)
            .into_iter()
            .map(|(name, f)| (name, f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
            .collect(),
    };
    let settings = project::settings(&root);
    cx.settings_plugins = settings
        .managed_plugins
        .iter()
        .chain(&settings.plugins)
        .filter_map(|p| cx.plugin(p))
        .filter_map(|(id, v)| Some((id, v?)))
        .collect();
    cx.settings_applied = settings.plugins.iter().filter_map(|p| cx.plugin(p)).map(|(id, _)| id).collect();

    let plugins: Vec<(String, Option<String>)> = script
        .plugins
        .iter()
        .chain(root_script.iter().flat_map(|s| s.plugins.iter()))
        .filter_map(|p| cx.plugin(p))
        .map(|(id, v)| {
            let v = v.or_else(|| cx.settings_plugins.iter().find(|(s, _)| *s == id).map(|(_, v)| v.clone()));
            (id, v)
        })
        .collect();
    cx.kotlin = plugins
        .iter()
        .find(|(id, v)| id.starts_with("org.jetbrains.kotlin.") && v.is_some())
        .and_then(|(_, v)| v.clone());
    // Spring Boot's plugin with dependency management brings its BOM along.
    if let Some((_, Some(boot))) = plugins.iter().find(|(id, _)| id == "org.springframework.boot")
        && plugins.iter().any(|(id, _)| id == "io.spring.dependency-management")
    {
        bom("org.springframework.boot", "spring-boot-dependencies", boot, &mut cx.managed);
    }
    for d in script.dependencies.iter().filter(|d| d.platform) {
        let resolved = match &d.notation {
            Notation::Module { group, name, version } => {
                version.as_ref().map(|v| (group.clone(), name.clone(), interpolate(v, &cx.variables)))
            }
            Notation::Catalog(alias) => cx
                .catalog
                .libraries
                .get(alias)
                .and_then(|l| Some((l.group.clone(), l.name.clone(), l.version.clone()?))),
            _ => None,
        };
        if let Some((g, n, v)) = resolved {
            bom(&g, &n, &v, &mut cx.managed);
        }
    }
    (cx, script, root_script)
}

/// The versions the project's platforms set, by `group:name`.
pub fn platforms(workspace: &Workspace) -> HashMap<String, String> {
    context(Path::new(&workspace.dir)).0.managed.into_iter().map(|(name, (version, _))| (name, version)).collect()
}

/// Whether the project applies one of Android's plugins: it gets the Android parts of
/// multiplatform libraries.
pub fn android(workspace: &Workspace) -> bool {
    let (cx, script, _) = context(Path::new(&workspace.dir));
    script.plugins.iter().filter_map(|p| cx.plugin(p)).any(|(id, _)| id.starts_with("com.android."))
}

/// The version of Kotlin, when the project applies a Kotlin plugin: it brings the standard
/// library along.
pub fn kotlin(workspace: &Workspace) -> Option<String> {
    let (cx, script, _) = context(Path::new(&workspace.dir));
    let applied =
        script.plugins.iter().filter_map(|p| cx.plugin(p)).any(|(id, _)| id.starts_with("org.jetbrains.kotlin."));
    applied.then_some(cx.kotlin).flatten()
}

pub fn packages(workspace: &Workspace) -> Result<Vec<Package>> {
    let dir = Path::new(&workspace.dir);
    let (cx, script, root_script) = context(dir);
    let resolved = crate::report::of_project(&project::root_of(dir), &workspace.path);

    let mut out: Vec<Package> = Vec::new();
    // In a multiplatform project the dependencies outside the source sets are Android's.
    let multiplatform = script.dependencies.iter().any(|d| d.target.is_some());
    let mut push = |name: String,
                    section: Section,
                    declared: String,
                    source: Source,
                    cache_key: Option<(String, String)>,
                    target: Option<String>| {
        if let Some(p) = out.iter_mut().find(|p| p.name == name && p.section == section) {
            if let Some(t) = target
                && !p.platforms.contains(&t)
            {
                p.platforms.push(t);
            }
            return;
        }
        let installed = cache_key.as_ref().and_then(|(g, n)| {
            // What Gradle chose, when it was asked for this; a version it chose may be higher.
            // A dependency a platform sets the version of was asked for without one.
            let chosen = resolved.as_ref().and_then(|r| {
                let name = format!("{g}:{n}");
                r.selected(&name, &declared).or_else(|| r.selected(&name, ""))
            });
            if let Some(v) = chosen {
                return Some(v);
            }
            let requirement = crate::registry::requirement(&declared);
            match n.strip_suffix(".gradle.plugin") {
                Some(id) if id == g => cache::plugin_installed(id, &requirement),
                _ => cache::installed_for_platform(g, n, &requirement),
            }
        });
        let description = match (&cache_key, &installed) {
            (Some((g, n)), Some(v)) => cache::pom(g, n, v).and_then(|p| p.description.or(p.name)),
            _ => None,
        };
        out.push(Package {
            name,
            section,
            declared,
            source,
            installed,
            description,
            platforms: target.into_iter().collect(),
        });
    };
    let library = |cx: &Context, key: &str, l: &Library| cx.module(&l.group, &l.name, l.version.clone(), Some(key));

    for d in &script.dependencies {
        let section = section(&d.configuration);
        let target = || d.target.clone().or_else(|| multiplatform.then(|| "android".to_owned()));
        match &d.notation {
            Notation::Module { group, name, version } => {
                let (declared, source) =
                    cx.module(group, name, version.as_deref().map(|v| interpolate(v, &cx.variables)), None);
                push(
                    format!("{group}:{name}"),
                    section,
                    declared,
                    source,
                    Some((group.clone(), name.clone())),
                    target(),
                );
            }
            Notation::Catalog(alias) => {
                if let Some(l) = cx.catalog.libraries.get(alias) {
                    let (declared, source) = library(&cx, alias, l);
                    push(
                        format!("{}:{}", l.group, l.name),
                        section,
                        declared,
                        source,
                        Some((l.group.clone(), l.name.clone())),
                        target(),
                    );
                }
            }
            Notation::Bundle(bundle) => {
                for alias in cx.catalog.bundles.get(bundle).cloned().unwrap_or_default() {
                    if let Some(l) = cx.catalog.libraries.get(&alias) {
                        let (declared, source) = library(&cx, &alias, l);
                        push(
                            format!("{}:{}", l.group, l.name),
                            section,
                            declared,
                            source,
                            Some((l.group.clone(), l.name.clone())),
                            target(),
                        );
                    }
                }
            }
            Notation::Project(path) => {
                let folder = project::folder(path);
                let name = folder.rsplit('/').next().unwrap_or(&folder).to_owned();
                push(name, section, String::new(), Source::Workspace, None, target());
            }
            Notation::Kotlin { module, version } => {
                let name = format!("kotlin-{module}");
                let (declared, source) = cx.module(KOTLIN_GROUP, &name, version.clone(), None);
                push(
                    format!("{KOTLIN_GROUP}:{name}"),
                    section,
                    declared,
                    source,
                    Some((KOTLIN_GROUP.to_owned(), name)),
                    target(),
                );
            }
        }
    }
    // The project's own plugins, with the version the settings give those written without one;
    // those the root project declares already count there. The root also lists what the settings
    // apply themselves.
    let at_root: Vec<String> =
        root_script.iter().flat_map(|s| s.plugins.iter()).filter_map(|p| cx.plugin(p)).map(|(id, _)| id).collect();
    let mut plugins: Vec<(String, Option<String>)> = script.plugins.iter().filter_map(|p| cx.plugin(p)).collect();
    if root_script.is_none() {
        plugins.extend(
            cx.settings_applied
                .iter()
                .filter(|id| !plugins.iter().any(|(p, _)| p == *id))
                .map(|id| (id.clone(), None))
                .collect::<Vec<_>>(),
        );
    }
    for (id, version) in plugins {
        let version = version.or_else(|| cx.settings_plugins.iter().find(|(s, _)| *s == id).map(|(_, v)| v.clone()));
        let Some(version) = version else { continue };
        if at_root.contains(&id) {
            continue;
        }
        let source = Source::Registry { name: marker(&id), range: version.clone() };
        let key = (id.clone(), format!("{id}.gradle.plugin"));
        push(id, Section::BuildDependencies, version, source, Some(key), None);
    }
    Ok(out)
}
