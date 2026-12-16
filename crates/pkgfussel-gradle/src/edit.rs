//! Where a build writes a version, and the edits that change, add and remove dependencies.
//! Everything is found in the text with its comments blanked out, so positions hold for the file
//! and the rest of it stays as it is.

use crate::catalog::{self, accessor};
use crate::project;
use crate::script::{
    self, CALL, EXT_ENTRY, EXTRA, KOTLIN, MAP_PART, Notation, PLATFORM, PLUGIN_ALIAS, PLUGIN_ID, PLUGIN_KOTLIN,
    VARIABLE, blocks, dependency_blocks, is_configuration, mask_comments,
};
use pkgfussel_core::{Error, ErrorKind, Result, Section, Source, Workspace};
use std::ops::Range;
use std::path::{Path, PathBuf};
use toml_edit::{Document, Item, TableLike};

/// Text to put in place of a range of a file; an empty range inserts.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub file: PathBuf,
    pub range: Range<usize>,
    pub text: String,
    pub what: String,
}

/// Where a version is, or where it goes when there is none yet.
#[derive(Debug, PartialEq)]
pub enum Site {
    Text {
        file: PathBuf,
        range: Range<usize>,
        what: String,
    },
    /// Before `at`, with the version wrapped in `before` and `after`.
    Insert {
        file: PathBuf,
        at: usize,
        before: String,
        after: String,
        what: String,
    },
}

impl Site {
    pub fn edit(self, version: &str) -> Edit {
        match self {
            Site::Text { file, range, what } => Edit { file, range, text: version.to_owned(), what },
            Site::Insert { file, at, before, after, what } => {
                Edit { file, range: at..at, text: format!("{before}{version}{after}"), what }
            }
        }
    }
}

fn read(file: &Path) -> Result<String> {
    std::fs::read_to_string(file).map_err(|e| Error::not_found(format!("{}: {e}", file.display())))
}

pub fn build_file(workspace: &Workspace) -> Result<PathBuf> {
    let dir = Path::new(&workspace.dir);
    project::first(dir, &project::BUILD)
        .ok_or_else(|| Error::not_found(format!("No build.gradle.kts or build.gradle in {}", dir.display())))
}

/// One dependency as written in a `dependencies` block.
pub struct Declaration {
    pub configuration: String,
    pub notation: Notation,
    /// The whole line, its line break included.
    pub line: Range<usize>,
    /// Where the arguments start.
    pub args: usize,
}

fn ranges(text: &str, name: &str) -> Vec<Range<usize>> {
    blocks(text, name).into_iter().map(|(start, inner)| start..start + inner.len()).collect()
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |i| at + i + 1)
}

/// Every declaration of the script's `dependencies` blocks, `buildscript` ones included,
/// constraints not.
pub fn declarations(masked: &str) -> Vec<Declaration> {
    let mut out = Vec::new();
    for (start, inner, set) in dependency_blocks(masked) {
        let constraints = ranges(inner, "constraints");
        for c in CALL.captures_iter(inner) {
            let whole = c.get(0).expect("match");
            if !is_configuration(&c[1]) || constraints.iter().any(|r| r.contains(&whole.start())) {
                continue;
            }
            if let Some((notation, _)) = script::notation(&c[3]) {
                let from = start + whole.start();
                out.push(Declaration {
                    configuration: script::configuration(set.as_deref(), &c[1]),
                    notation,
                    line: from..line_end(masked, start + whole.end()),
                    args: start + c.get(3).expect("args").start(),
                });
            }
        }
    }
    out
}

/// In the arguments of a declaration: the version and where a missing one goes.
enum Written {
    Version(Range<usize>),
    /// The end of `group:name` inside the quotes, or of the map's last entry.
    Missing {
        at: usize,
        map: bool,
    },
}

fn written(args: &str) -> Option<Written> {
    let skip = PLATFORM.find(args.trim_start()).map_or(0, |m| m.end()) + (args.len() - args.trim_start().len());
    let rest = &args[skip..];
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
    if let Some(q) = quote {
        let end = rest[1..].find(q)? + 1;
        let inner = &rest[1..end];
        let coordinates = inner.split('@').next().unwrap_or(inner);
        let mut colons = coordinates.match_indices(':').map(|(i, _)| i);
        let _ = colons.next()?;
        return Some(match colons.next() {
            Some(i) => Written::Version(skip + 1 + i + 1..skip + 1 + coordinates.len()),
            None => Written::Missing { at: skip + 1 + coordinates.len(), map: false },
        });
    }
    if rest.starts_with("group") {
        let mut last = 0;
        for c in MAP_PART.captures_iter(rest) {
            if &c[1] == "version" {
                let v = c.get(2)?;
                return Some(Written::Version(skip + v.start()..skip + v.end()));
            }
            last = c.get(0)?.end();
        }
        return Some(Written::Missing { at: skip + last, map: true });
    }
    None
}

/// Where the variable `name` gets its value: the project's script, its `gradle.properties`,
/// then the same of the root project.
fn variable(root: &Path, dir: &Path, name: &str) -> Result<Site> {
    let dirs: Vec<&Path> = if root == dir { vec![dir] } else { vec![dir, root] };
    for d in dirs {
        if let Some(file) = project::first(d, &project::BUILD) {
            let masked = mask_comments(&read(&file)?);
            let found = VARIABLE
                .captures_iter(&masked)
                .chain(EXTRA.captures_iter(&masked))
                .find(|c| &c[1] == name)
                .and_then(|c| c.get(2).map(|m| m.range()))
                .or_else(|| {
                    blocks(&masked, "ext").into_iter().find_map(|(start, inner)| {
                        let c = EXT_ENTRY.captures_iter(inner).find(|c| &c[1] == name)?;
                        Some(start + c.get(2)?.start()..start + c.get(2)?.end())
                    })
                });
            if let Some(range) = found {
                return Ok(Site::Text { file, range, what: name.to_owned() });
            }
        }
        let file = d.join(project::PROPERTIES);
        if let Ok(text) = std::fs::read_to_string(&file) {
            let mut at = 0;
            for line in text.split_inclusive('\n') {
                let body = line.trim_end_matches(['\n', '\r']);
                if let Some(sep) = body.find(['=', ':'])
                    && body[..sep].trim() == name
                    && !body.trim_start().starts_with(['#', '!'])
                {
                    let value = &body[sep + 1..];
                    let lead = value.len() - value.trim_start().len();
                    let start = at + sep + 1 + lead;
                    return Ok(Site::Text { file, range: start..start + value.trim().len(), what: name.to_owned() });
                }
                at += line.len();
            }
        }
    }
    Err(Error::not_found(format!("The variable {name} is set nowhere in the build's scripts or gradle.properties")))
}

/// The text inside the quotes of a string item.
fn inner(item: &Item, text: &str) -> Option<Range<usize>> {
    let span = item.span()?;
    matches!(text.as_bytes().get(span.start), Some(b'"' | b'\'')).then(|| span.start + 1..span.end - 1)
}

fn rich(item: &Item, text: &str) -> Option<Range<usize>> {
    inner(item, text).or_else(|| {
        let table = item.as_table_like()?;
        ["strictly", "require", "prefer"].iter().find_map(|k| inner(table.get(k)?, text))
    })
}

/// The version of a catalog entry: written in it, or in `[versions]`.
fn entry_version(doc: &Document<&str>, table: &dyn TableLike, text: &str, file: &Path, alias: &str) -> Result<Site> {
    let what = |w: &str| w.to_owned();
    match table.get("version") {
        Some(v) if v.is_str() => {
            Ok(Site::Text { file: file.into(), range: inner(v, text).unwrap_or_default(), what: what(alias) })
        }
        Some(v) => {
            let t = v.as_table_like().ok_or_else(|| {
                Error::unsupported(format!("The version of {alias} is written in a way pkgfussel cannot change"))
            })?;
            if let Some(r) = t.get("ref").and_then(Item::as_str) {
                let item = doc
                    .get("versions")
                    .and_then(|v| v.get(r))
                    .ok_or_else(|| Error::not_found(format!("[versions] has no {r}")))?;
                let range = rich(item, text).ok_or_else(|| {
                    Error::unsupported(format!("The version {r} is written in a way pkgfussel cannot change"))
                })?;
                return Ok(Site::Text { file: file.into(), range, what: what(r) });
            }
            let range = rich(v, text).ok_or_else(|| {
                Error::unsupported(format!("The version of {alias} is written in a way pkgfussel cannot change"))
            })?;
            Ok(Site::Text { file: file.into(), range, what: what(alias) })
        }
        None => Err(Error::unsupported(format!("{alias} has no version in the catalog"))),
    }
}

fn catalog_entry<'d>(doc: &'d Document<&str>, table: &str, alias: &str) -> Option<&'d Item> {
    let wanted = accessor(alias);
    doc.get(table)?.as_table_like()?.iter().find(|(k, _)| accessor(k) == wanted).map(|(_, v)| v)
}

/// The catalog file of `key` and the alias in it.
fn catalog_file<'k>(root: &Path, key: &'k str) -> Result<(PathBuf, &'k str)> {
    catalog::file_of(root, key).ok_or_else(|| Error::not_found(format!("No catalog has {}", catalog::reference(key))))
}

/// The version of the catalog's library `key`; one without a version gets it inserted.
pub fn catalog_library(root: &Path, key: &str) -> Result<Site> {
    let (file, alias) = catalog_file(root, key)?;
    let text = read(&file)?;
    let doc = Document::parse(text.as_str()).map_err(|e| Error::invalid(format!("{}: {e}", file.display())))?;
    let item = catalog_entry(&doc, "libraries", alias)
        .ok_or_else(|| Error::not_found(format!("The catalog has no library {alias}")))?;
    if let Some(s) = item.as_str() {
        let range = inner(item, &text).unwrap_or_default();
        return Ok(match s.match_indices(':').nth(1) {
            Some((i, _)) => Site::Text { file, range: range.start + i + 1..range.end, what: alias.to_owned() },
            None => {
                Site::Insert { file, at: range.end, before: ":".into(), after: String::new(), what: alias.to_owned() }
            }
        });
    }
    let table = item.as_table_like().ok_or_else(|| Error::invalid(format!("The catalog's {alias} is no library")))?;
    if table.get("version").is_none()
        && let Some(span) = item.span()
    {
        // An inline table: the version goes before its closing brace.
        let at = text[..span.end - 1].trim_end().len();
        return Ok(Site::Insert {
            file,
            at,
            before: ", version = \"".into(),
            after: "\"".into(),
            what: alias.to_owned(),
        });
    }
    entry_version(&doc, table, &text, &file, alias)
}

fn catalog_plugin(root: &Path, key: &str) -> Result<Site> {
    let (file, alias) = catalog_file(root, key)?;
    let text = read(&file)?;
    let doc = Document::parse(text.as_str()).map_err(|e| Error::invalid(format!("{}: {e}", file.display())))?;
    let item = catalog_entry(&doc, "plugins", alias)
        .ok_or_else(|| Error::not_found(format!("The catalog has no plugin {alias}")))?;
    if let Some(s) = item.as_str() {
        let range = inner(item, &text).unwrap_or_default();
        let (i, _) = s
            .match_indices(':')
            .next()
            .ok_or_else(|| Error::unsupported(format!("The catalog's plugin {alias} has no version")))?;
        return Ok(Site::Text { file, range: range.start + i + 1..range.end, what: alias.to_owned() });
    }
    let table = item.as_table_like().ok_or_else(|| Error::invalid(format!("The catalog's {alias} is no plugin")))?;
    entry_version(&doc, table, &text, &file, alias)
}

const KOTLIN_GROUP: &str = "org.jetbrains.kotlin";

/// The platform (BOM) that sets the version of `name` in the workspace, if one does.
fn platform_of(workspace: &Workspace, name: &str) -> Option<String> {
    crate::packages::packages(workspace).ok()?.into_iter().find_map(|p| match p.source {
        Source::Catalog { catalog } if p.name == name && catalog.contains(':') => Some(catalog),
        _ => None,
    })
}

/// Where the version of the dependency or plugin `name` of the workspace is written. One a
/// platform sets is changed in the platform's declaration.
pub fn site(root: &Path, workspace: &Workspace, name: &str) -> Result<Site> {
    match platform_of(workspace, name) {
        Some(platform) => site_of(root, workspace, &platform),
        None => site_of(root, workspace, name),
    }
}

/// In the project's script, else in a convention script it applies.
fn site_of(root: &Path, workspace: &Workspace, name: &str) -> Result<Site> {
    let dir = Path::new(&workspace.dir);
    let found = site_in(root, dir, build_file(workspace)?, name);
    if !matches!(&found, Err(e) if e.kind == ErrorKind::NotFound) {
        return found;
    }
    for file in crate::convention::applied(dir) {
        let site = site_in(root, dir, file, name);
        if !matches!(&site, Err(e) if e.kind == ErrorKind::NotFound) {
            return site;
        }
    }
    found
}

fn site_in(root: &Path, dir: &Path, file: PathBuf, name: &str) -> Result<Site> {
    let text = read(&file)?;
    let masked = mask_comments(&text);
    let catalog = catalog::load(root);
    for d in declarations(&masked) {
        let args = &masked[d.args..d.line.end];
        match &d.notation {
            Notation::Module { group, name: artifact, .. } if format!("{group}:{artifact}") == name => {
                return match written(args) {
                    Some(Written::Version(r)) => {
                        let range = d.args + r.start..d.args + r.end;
                        match script::reference(&text[range.clone()]) {
                            Some(var) => variable(root, dir, &var),
                            None if text[range.clone()].contains('$') => Err(Error::unsupported(format!(
                                "The version of {name} is built from variables; change it in {}",
                                file.display()
                            ))),
                            None => Ok(Site::Text { file, range, what: name.to_owned() }),
                        }
                    }
                    Some(Written::Missing { at, map }) => Ok(Site::Insert {
                        file,
                        at: d.args + at,
                        before: if map { ", version: '" } else { ":" }.into(),
                        after: if map { "'" } else { "" }.into(),
                        what: name.to_owned(),
                    }),
                    None => Err(Error::unsupported(format!("{name} is written in a way pkgfussel cannot change"))),
                };
            }
            Notation::Catalog(alias)
                if catalog.libraries.get(alias).is_some_and(|l| format!("{}:{}", l.group, l.name) == name) =>
            {
                return catalog_library(root, alias);
            }
            Notation::Bundle(bundle) => {
                let found = catalog
                    .bundles
                    .get(bundle)
                    .into_iter()
                    .flatten()
                    .find(|a| catalog.libraries.get(*a).is_some_and(|l| format!("{}:{}", l.group, l.name) == name));
                if let Some(alias) = found {
                    return catalog_library(root, alias);
                }
            }
            Notation::Kotlin { module, .. } if format!("{KOTLIN_GROUP}:kotlin-{module}") == name => {
                let c = KOTLIN
                    .captures(args.trim_start())
                    .ok_or_else(|| Error::unsupported(format!("{name} is written in a way pkgfussel cannot change")))?;
                let lead = args.len() - args.trim_start().len();
                return match c.get(2) {
                    Some(v) => Ok(Site::Text {
                        file,
                        range: d.args + lead + v.start()..d.args + lead + v.end(),
                        what: name.to_owned(),
                    }),
                    None => Err(Error::unsupported(format!(
                        "{name} follows the version of the Kotlin plugin; change the plugin"
                    ))),
                };
            }
            _ => {}
        }
    }
    // Plugins: here, else with the version the settings give them.
    let mut unversioned = false;
    if let Some(site) = plugin_site(&file, &masked, &catalog, root, name, &mut unversioned) {
        return site;
    }
    if let Some(settings) = project::first(root, &project::SETTINGS) {
        let masked = mask_comments(&read(&settings)?);
        if let Some(site) = plugin_site(&settings, &masked, &catalog, root, name, &mut unversioned) {
            return site;
        }
    }
    if unversioned {
        return Err(Error::unsupported(format!("{name} has no version here; it comes from the root project")));
    }
    Err(Error::not_found(format!("{name} is not declared in {}", file.display())))
}

/// Where the plugin `name` has its version in the `plugins { }` blocks of `file`; `unversioned`
/// notes one declared without.
fn plugin_site(
    file: &Path,
    masked: &str,
    catalog: &catalog::Catalog,
    root: &Path,
    name: &str,
    unversioned: &mut bool,
) -> Option<Result<Site>> {
    for (start, inner) in blocks(masked, "plugins") {
        let at = |m: regex::Match| start + m.start()..start + m.end();
        let ids = PLUGIN_ID.captures_iter(inner).map(|c| (c[1].to_owned(), c.get(2).map(at))).chain(
            PLUGIN_KOTLIN.captures_iter(inner).map(|c| (format!("org.jetbrains.kotlin.{}", &c[1]), c.get(2).map(at))),
        );
        for (id, version) in ids {
            if id == name {
                match version {
                    Some(range) => {
                        return Some(Ok(Site::Text { file: file.to_path_buf(), range, what: name.to_owned() }));
                    }
                    None => *unversioned = true,
                }
            }
        }
        for c in PLUGIN_ALIAS.captures_iter(inner) {
            let key = script::plugin_alias(&c);
            if catalog.plugins.get(&key).is_some_and(|(id, _)| id == name) {
                return Some(catalog_plugin(root, &key));
            }
        }
    }
    None
}

/// The configuration a section adds to.
pub fn configuration(section: Section) -> Result<&'static str> {
    match section {
        Section::Dependencies => Ok("implementation"),
        Section::DevDependencies => Ok("testImplementation"),
        Section::PeerDependencies => Ok("compileOnly"),
        _ => Err(Error::invalid("Gradle dependencies go in runtime, test or compile only")),
    }
}

/// A new alias for `group:name` in the catalog, unlike any it has.
fn new_alias(catalog: &catalog::Catalog, group: &str, name: &str) -> String {
    let clean = |s: &str| {
        let s: String =
            s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
    };
    let mut base = clean(name);
    if !base.starts_with(|c: char| c.is_ascii_alphabetic())
        || ["bundles", "plugins", "versions"].iter().any(|r| base.starts_with(r))
    {
        base = format!("{}-{base}", clean(group.rsplit('.').next().unwrap_or(group)));
    }
    let free =
        |a: &str| !catalog.libraries.keys().any(|k| k == &accessor(a) || k.starts_with(&format!("{}.", accessor(a))));
    if free(&base) {
        return base;
    }
    let longer = format!("{}-{base}", clean(group.rsplit('.').next().unwrap_or(group)));
    if free(&longer) {
        return longer;
    }
    (2..).map(|n| format!("{longer}{n}")).find(|a| free(a)).expect("a free alias")
}

/// The line for `[libraries]`, put after its last entry.
fn catalog_insert(text: &str, line: &str) -> (usize, String) {
    let mut at = 0;
    let mut start = None;
    let mut end = text.len();
    for l in text.split_inclusive('\n') {
        let t = l.trim();
        if start.is_some() && t.starts_with('[') {
            end = at;
            break;
        }
        if t == "[libraries]" {
            start = Some(at + l.len());
        }
        at += l.len();
    }
    let Some(start) = start else {
        let sep = if text.is_empty() || text.ends_with("\n\n") {
            ""
        } else if text.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        return (text.len(), format!("{sep}[libraries]\n{line}\n"));
    };
    // After the last line with something on it.
    let body = &text[start..end];
    let filled = body.trim_end().len();
    let at = if filled == 0 { start } else { line_end(text, start + filled - 1) };
    let newline = if at > 0 && !text[..at].ends_with('\n') { "\n" } else { "" };
    (at, format!("{newline}{line}\n"))
}

/// The edits that add `group:name` in `range` to the workspace: to the catalog when the build
/// has one, and to the script.
pub fn add(
    root: &Path,
    workspace: &Workspace,
    name: &str,
    section: Section,
    range: &str,
    platforms: &[String],
) -> Result<Vec<Edit>> {
    let (group, artifact) = name
        .split_once(':')
        .filter(|(g, a)| !g.is_empty() && !a.is_empty() && !a.contains(':'))
        .ok_or_else(|| Error::invalid(format!("{name} is no group:name")))?;
    let configuration = configuration(section)?;
    let file = build_file(workspace)?;
    let text = read(&file)?;
    let masked = mask_comments(&text);
    let kotlin = file.extension().is_some_and(|e| e == "kts");
    let mut edits = Vec::new();

    let catalog_file = root.join(catalog::FILE);
    let catalog = catalog::load(root);
    let existing = catalog
        .libraries
        .iter()
        .find(|(_, l)| l.group == group && l.name == artifact)
        .map(|(a, l)| (a.clone(), l.version.clone()));
    let notation = if existing.is_some() || catalog_file.is_file() {
        match existing {
            Some((key, version)) if version.as_deref() == Some(range) => catalog::reference(&key),
            // Another version than the catalog's: other projects keep theirs.
            Some(_) if kotlin => format!("\"{name}:{range}\""),
            Some(_) => format!("'{name}:{range}'"),
            None => {
                let alias = new_alias(&catalog, group, artifact);
                let catalog_text = read(&catalog_file)?;
                let (at, line) = catalog_insert(
                    &catalog_text,
                    &format!("{alias} = {{ module = \"{name}\", version = \"{range}\" }}"),
                );
                edits.push(Edit { file: catalog_file, range: at..at, text: line, what: format!("add {alias}") });
                catalog::reference(&alias)
            }
        }
    } else if kotlin {
        format!("\"{name}:{range}\"")
    } else {
        format!("'{name}:{range}'")
    };
    // Kotlin Multiplatform: into a source set of each platform, the common one unless others are asked for.
    let found = dependency_blocks(&masked);
    let multiplatform = found.iter().any(|(_, _, set)| set.is_some());
    if !platforms.is_empty() && !multiplatform {
        return Err(Error::invalid(format!("{} has no source sets for platforms", file.display())));
    }
    let indent_at = |at: usize| -> String {
        let open = masked[..at].rfind('\n').map_or(0, |i| i + 1);
        masked[open..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
    };
    let buildscript = ranges(&masked, "buildscript");
    let site = |platform: &str| -> (usize, String) {
        let test = section == Section::DevDependencies;
        let kind = if test { "Test" } else { "Main" };
        // An existing source set of the platform and kind, else its usual name.
        let named = found
            .iter()
            .filter_map(|(_, _, s)| s.as_deref())
            .filter(|s| script::target(s) == platform && s.ends_with(kind))
            .min_by_key(|s| s.len())
            .map(str::to_owned)
            .unwrap_or_else(|| match (platform, test) {
                ("android", true) => "androidUnitTest".to_owned(),
                _ => format!("{platform}{kind}"),
            });
        let (set, configuration) = match (multiplatform, test) {
            (false, _) => (None, configuration),
            (true, true) => (Some(named.as_str()), "implementation"),
            (true, false) => (Some(named.as_str()), configuration),
        };
        let call = if kotlin { format!("{configuration}({notation})") } else { format!("{configuration} {notation}") };
        let wanted = script::configuration(set, configuration);
        let target =
            found.iter().find(|(start, _, s)| s.as_deref() == set && !buildscript.iter().any(|r| r.contains(start)));
        // A new source set goes after the last one of its kind, else after the last one.
        let after = found
            .iter()
            .rev()
            .find(|(_, _, s)| s.as_deref().is_some_and(|s| s.ends_with(kind)))
            .or_else(|| found.iter().rev().find(|(_, _, s)| s.is_some()));
        match (target, after) {
            (Some((start, inner, _)), _) => {
                let (start, inner) = (*start, *inner);
                let declared: Vec<Declaration> = declarations(&masked)
                    .into_iter()
                    .filter(|d| d.line.start >= start && d.line.start < start + inner.len())
                    .collect();
                let anchor = declared.iter().rev().find(|d| d.configuration == wanted).or(declared.last());
                match anchor {
                    Some(d) => {
                        let indent = indent_at(d.line.start + 1);
                        let end = d.line.end;
                        let newline = if masked[..end].ends_with('\n') { "" } else { "\n" };
                        (end, format!("{newline}{indent}{call}\n"))
                    }
                    None => (start, format!("\n{}    {call}", indent_at(start))),
                }
            }
            (None, Some((start, inner, _))) if set.is_some() => {
                // After the whole block of a source set that holds its `dependencies { … }`.
                let (indent, end) = match script::source_set_block_end(&masked, *start) {
                    Some(end) => (indent_at(script::enclosing(&masked, start - 1).unwrap_or(*start)), end),
                    None => (indent_at(*start), start + inner.len()),
                };
                let at = line_end(&masked, end);
                let newline = if masked[..at].ends_with('\n') { "" } else { "\n" };
                (
                    at,
                    format!(
                        "{newline}{indent}{}.dependencies {{\n{indent}    {call}\n{indent}}}\n",
                        set.unwrap_or_default()
                    ),
                )
            }
            _ => {
                let sep = if text.is_empty() {
                    ""
                } else if text.ends_with('\n') {
                    "\n"
                } else {
                    "\n\n"
                };
                (text.len(), format!("{sep}dependencies {{\n    {call}\n}}\n"))
            }
        }
    };
    let mut sites: Vec<(usize, String)> = Vec::new();
    for platform in if platforms.is_empty() { vec!["common"] } else { platforms.iter().map(String::as_str).collect() } {
        let (at, insert) = site(platform);
        // Two new source sets after the same one go in as one.
        match sites.iter_mut().find(|(a, _)| *a == at) {
            Some((_, text)) => text.push_str(insert.trim_start_matches('\n')),
            None => sites.push((at, insert)),
        }
    }
    for (at, insert) in sites {
        edits.push(Edit { file: file.clone(), range: at..at, text: insert, what: format!("add {name}") });
    }
    Ok(edits)
}

/// The edits that take the dependencies and plugins `names` out of the workspace's script. The
/// catalog keeps its entries: other projects may use them.
pub fn remove(root: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Edit>> {
    let file = build_file(workspace)?;
    let masked = mask_comments(&read(&file)?);
    let catalog = catalog::load(root);
    let module = |l: &catalog::Library| format!("{}:{}", l.group, l.name);
    let mut edits = Vec::new();
    let mut gone = Vec::new();
    for d in declarations(&masked) {
        let found = match &d.notation {
            Notation::Module { group, name, .. } => Some(format!("{group}:{name}")),
            Notation::Catalog(alias) => catalog.libraries.get(alias).map(module),
            Notation::Kotlin { module, .. } => Some(format!("{KOTLIN_GROUP}:kotlin-{module}")),
            Notation::Project(path) => Some(project::folder(path).rsplit('/').next().unwrap_or_default().to_owned()),
            Notation::Bundle(bundle) => {
                let members: Vec<String> = catalog
                    .bundles
                    .get(bundle)
                    .into_iter()
                    .flatten()
                    .filter_map(|a| catalog.libraries.get(a).map(module))
                    .collect();
                if let Some(n) = names.iter().find(|n| members.contains(n)) {
                    return Err(Error::unsupported(format!(
                        "{n} comes with the bundle {bundle}; take it out of the bundle in the catalog"
                    )));
                }
                None
            }
        };
        if let Some(n) = found.filter(|n| names.contains(n)) {
            edits.push(Edit { file: file.clone(), range: d.line, text: String::new(), what: format!("remove {n}") });
            gone.push(n);
        }
    }
    for (start, inner) in blocks(&masked, "plugins") {
        let ids =
            PLUGIN_ID
                .captures_iter(inner)
                .filter_map(|c| Some((c.get(1)?.start(), c[1].to_owned())))
                .chain(
                    PLUGIN_KOTLIN
                        .captures_iter(inner)
                        .filter_map(|c| Some((c.get(1)?.start(), format!("org.jetbrains.kotlin.{}", &c[1])))),
                )
                .chain(PLUGIN_ALIAS.captures_iter(inner).filter_map(|c| {
                    Some((c.get(1)?.start(), catalog.plugins.get(&script::plugin_alias(&c))?.0.clone()))
                }));
        for (at, id) in ids {
            if names.contains(&id) {
                let at = start + at;
                let line_start = masked[..at].rfind('\n').map_or(0, |i| i + 1);
                edits.push(Edit {
                    file: file.clone(),
                    range: line_start..line_end(&masked, at),
                    text: String::new(),
                    what: format!("remove {id}"),
                });
                gone.push(id);
            }
        }
    }
    if let Some(missing) = names.iter().find(|n| !gone.contains(n)) {
        let dir = Path::new(&workspace.dir);
        let convention =
            crate::convention::applied(dir).into_iter().find(|f| site_in(root, dir, f.clone(), missing).is_ok());
        if let Some(convention) = convention {
            return Err(Error::unsupported(format!(
                "{missing} comes from the convention plugin {}; take it out there",
                convention.display()
            )));
        }
        return Err(Error::not_found(format!("{missing} is not declared in {}", file.display())));
    }
    Ok(edits)
}
