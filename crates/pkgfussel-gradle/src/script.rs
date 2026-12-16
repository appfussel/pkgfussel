//! What a build script declares, read from its text: Gradle runs Groovy and Kotlin, so this
//! knows the common ways only. Dependencies as `"group:name:version"`, as a map of group, name
//! and version, from the version catalog (`libs.…`), `project(":…")`, `kotlin("…")` and
//! `platform(…)`; plugins with their versions; repositories; and simple variables.

use crate::catalog;
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

/// How a dependency is written.
#[derive(Clone, Debug, PartialEq)]
pub enum Notation {
    /// `group:name` with the version as written, `None` when there is none.
    Module { group: String, name: String, version: Option<String> },
    /// `libs.some.alias`, without `libs.`.
    Catalog(String),
    /// `libs.bundles.name`.
    Bundle(String),
    /// Another project of the build, as its path like `:core`.
    Project(String),
    /// `kotlin("stdlib")`, with a version when it names one.
    Kotlin { module: String, version: Option<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
    pub configuration: String,
    pub notation: Notation,
    /// Wrapped in `platform(…)` or `enforcedPlatform(…)`: a BOM.
    pub platform: bool,
    /// The Kotlin Multiplatform platform of its source set, like `common`, `android` or `ios`.
    pub target: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PluginNotation {
    Id {
        id: String,
        version: Option<String>,
    },
    /// `alias(libs.plugins.name)`, without `libs.plugins.`.
    Catalog(String),
}

#[derive(Debug, Default)]
pub struct Script {
    pub dependencies: Vec<Declared>,
    pub plugins: Vec<PluginNotation>,
    /// Plugins `pluginManagement` gives a version without applying them, in a settings script.
    pub managed_plugins: Vec<PluginNotation>,
    /// Repository URLs, in the order written.
    pub repositories: Vec<String>,
    pub variables: HashMap<String, String>,
    /// `rootProject.name`, in a settings script.
    pub root_name: Option<String>,
    /// Paths of `include(…)`, in a settings script.
    pub includes: Vec<String>,
}

pub const CENTRAL: &str = "https://repo.maven.apache.org/maven2";
pub const GOOGLE: &str = "https://dl.google.com/dl/android/maven2";
pub const PLUGIN_PORTAL: &str = "https://plugins.gradle.org/m2";

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid pattern")
}

/// Blank for every character of a comment, newlines kept: positions stay those of the file.
fn blank(out: &mut String, c: char) {
    if c == '\n' {
        out.push('\n');
    } else {
        out.extend(std::iter::repeat_n(' ', c.len_utf8()));
    }
}

/// The text with its comments blanked out; strings stay as they are.
pub fn mask_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => {
                out.push(' ');
                while let Some(n) = chars.next_if(|&n| n != '\n') {
                    blank(&mut out, n);
                }
            }
            ('/', Some('*')) => {
                out.push_str("  ");
                chars.next();
                let mut last = ' ';
                for n in chars.by_ref() {
                    blank(&mut out, n);
                    if last == '*' && n == '/' {
                        break;
                    }
                    last = n;
                }
            }
            ('"' | '\'', _) => {
                quote = Some(c);
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// The insides of every `name { … }` block, outermost ones only, each with where it starts.
pub fn blocks<'a>(text: &'a str, name: &str) -> Vec<(usize, &'a str)> {
    let open = re(&format!(r"(?:^|[^\w.]){}\s*\{{", regex::escape(name)));
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(m) = open.find_at(text, from) {
        let start = m.end();
        let Some(end) = closing(text, start) else { break };
        out.push((start, &text[start..end]));
        from = end;
    }
    out
}

/// Where the brace opened right before `start` closes.
pub(crate) fn closing(text: &str, start: usize) -> Option<usize> {
    let mut depth = 1;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in text[start..].char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(start + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// `text` with the insides of the `name` blocks emptied.
fn without(text: &str, name: &str) -> String {
    let mut out = text.to_owned();
    for (start, inner) in blocks(text, name).into_iter().rev() {
        out.replace_range(start..start + inner.len(), "");
    }
    out
}

/// Whether `name` is a dependency configuration: Gradle's own, Android's variants and the
/// annotation processors.
pub(crate) fn is_configuration(name: &str) -> bool {
    const PLAIN: [&str; 14] = [
        "implementation",
        "api",
        "compileOnly",
        "compileOnlyApi",
        "runtimeOnly",
        "compile",
        "runtime",
        "annotationProcessor",
        "classpath",
        "kapt",
        "ksp",
        "providedCompile",
        "providedRuntime",
        "developmentOnly",
    ];
    const ENDINGS: [&str; 6] =
        ["Implementation", "Api", "CompileOnly", "RuntimeOnly", "AnnotationProcessor", "Compile"];
    PLAIN.contains(&name)
        || ENDINGS.iter().any(|e| name.len() > e.len() && name.ends_with(e))
        || ((name.starts_with("kapt") || name.starts_with("ksp")) && name.len() > 4)
        || name == "coreLibraryDesugaring"
}

/// A call, `implementation(…)` or `implementation …`; convention scripts in Kotlin write
/// `"implementation"(…)`.
pub(crate) static CALL: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?m)^[ \t]*"?([A-Za-z_][A-Za-z0-9_]*)"?[ \t]*(\(|[ \t]+)[ \t]*(.*)$"#));
static STRING: LazyLock<Regex> = LazyLock::new(|| re(r#"^["']([^"']*)["']"#));
pub(crate) static MAP_PART: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\b(group|name|version)\s*[:=]\s*["']([^"']*)["']"#));
/// A catalog looked up by name in a convention script: `libs.findLibrary("x").get()`, also on
/// `versionCatalogs.named("tools")`.
static FIND: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"^(?:[\w.]*named\s*\(\s*"(\w+)"\s*\)\s*\.|(\w+)\s*\.)\s*find(Library|Bundle)\s*\(\s*"([^"]+)""#)
});
/// `libs.some.alias` or the accessor of another catalog; what no catalog has is left out later.
static ACCESSOR: LazyLock<Regex> = LazyLock::new(|| re(r"^([a-z][A-Za-z0-9_]*)\.([A-Za-z0-9_.]+)"));
static PROJECT: LazyLock<Regex> = LazyLock::new(|| re(r#"^project\s*\(\s*(?:path\s*[:=]\s*)?["']([^"']+)["']"#));
pub(crate) static KOTLIN: LazyLock<Regex> =
    LazyLock::new(|| re(r#"^kotlin\s*\(\s*["']([^"']+)["'](?:\s*,\s*["']([^"']+)["'])?"#));
pub(crate) static PLATFORM: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:enforcedPlatform|platform)\s*\(\s*"));

/// The dependency in the arguments `args` of a configuration.
pub(crate) fn notation(args: &str) -> Option<(Notation, bool)> {
    let args = args.trim();
    if let Some(m) = PLATFORM.find(args) {
        return notation(&args[m.end()..]).map(|(n, _)| (n, true));
    }
    if let Some(c) = STRING.captures(args) {
        let mut parts = c[1].split('@').next().unwrap_or_default().split(':');
        let (group, name) = (parts.next()?.to_owned(), parts.next()?.to_owned());
        let version = parts.next().filter(|v| !v.is_empty()).map(str::to_owned);
        return Some((Notation::Module { group, name, version }, false));
    }
    if args.starts_with("group") {
        let parts: HashMap<String, String> =
            MAP_PART.captures_iter(args).map(|c| (c[1].to_owned(), c[2].to_owned())).collect();
        return Some((
            Notation::Module {
                group: parts.get("group")?.clone(),
                name: parts.get("name")?.clone(),
                version: parts.get("version").cloned(),
            },
            false,
        ));
    }
    if let Some(c) = FIND.captures(args) {
        let name = c.get(1).map_or(catalog::DEFAULT, |n| n.as_str());
        let key = catalog::key(name, &catalog::accessor(&c[4]));
        return Some((if &c[3] == "Bundle" { Notation::Bundle(key) } else { Notation::Catalog(key) }, false));
    }
    if let Some(c) = ACCESSOR.captures(args)
        && !NO_CATALOG.contains(&&c[1])
    {
        return match catalog::parse_accessor(&c[1], &c[2]) {
            (key, catalog::Kind::Bundle) => Some((Notation::Bundle(key), false)),
            (key, catalog::Kind::Library) => Some((Notation::Catalog(key), false)),
            (_, catalog::Kind::Plugin) => None,
        };
    }
    if let Some(c) = PROJECT.captures(args) {
        return Some((Notation::Project(c[1].to_owned()), false));
    }
    if let Some(c) = KOTLIN.captures(args) {
        return Some((
            Notation::Kotlin { module: c[1].to_owned(), version: c.get(2).map(|v| v.as_str().to_owned()) },
            false,
        ));
    }
    None
}

static DEPENDENCIES: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|[^\w.])(?:(\w+)\s*\.\s*)?dependencies\s*\{"));

/// The insides of every `dependencies { … }` block, outermost ones only, each with where it
/// starts and the Kotlin source set it belongs to, as in `commonMain.dependencies { … }` or
/// `val commonMain by getting { dependencies { … } }`.
pub fn dependency_blocks(text: &str) -> Vec<(usize, &str, Option<String>)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(c) = DEPENDENCIES.captures_at(text, from) {
        let start = c.get(0).expect("match").end();
        let Some(end) = closing(text, start) else { break };
        let set = match c.get(1) {
            Some(m) => Some(m.as_str().to_owned()),
            None => enclosing(text, start - 1).and_then(|brace| source_set_at(text, brace)),
        };
        out.push((start, &text[start..end], set));
        from = end;
    }
    out
}

/// The `{` of the block around `at`.
pub fn enclosing(text: &str, at: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in text[..at].char_indices().rev() {
        match c {
            '}' => depth += 1,
            '{' if depth == 0 => return Some(i),
            '{' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// What opens a source set's block: `val iosMain by creating`, `named("iosMain")`, `iosMain`.
static SOURCE_SET_OPENER: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?:val\s+(\w+)\s+by\s+\w+|(?:getByName|named|create|maybeCreate|register)\s*\(\s*"(\w+)"\s*\)|(?:^|[^\w.])(\w+))\s*$"#,
    )
});

/// Whether `name` looks like a Kotlin source set: `commonMain`, `iosArm64Main`, `androidUnitTest`.
pub fn is_source_set(name: &str) -> bool {
    let rest = name.trim_start_matches(|c: char| c.is_ascii_lowercase());
    rest.len() < name.len() && (name.ends_with("Main") || name.ends_with("Test")) && !rest.is_empty()
}

/// The source set the block opening at `brace` configures.
pub fn source_set_at(text: &str, brace: usize) -> Option<String> {
    let line = text[..brace].rfind('\n').map_or(0, |i| i + 1);
    let c = SOURCE_SET_OPENER.captures(text[line..brace].trim_end())?;
    let name = c.get(1).or(c.get(2)).or(c.get(3))?.as_str();
    is_source_set(name).then(|| name.to_owned())
}

/// Where the block of the source set a nested `dependencies {` starting at `start` is in ends:
/// after its `}`.
pub fn source_set_block_end(text: &str, start: usize) -> Option<usize> {
    let outer = enclosing(text, start.checked_sub(1)?)?;
    source_set_at(text, outer)?;
    Some(closing(text, outer + 1)? + 1)
}

/// The platform of a source set: `commonMain` is `common`, `iosArm64Main` `ios`,
/// `androidUnitTest` `android`.
pub fn target(source_set: &str) -> String {
    source_set.chars().take_while(char::is_ascii_lowercase).collect()
}

/// The configuration a source set's dependency goes in: `implementation` in `commonTest` is
/// `commonTestImplementation`.
pub fn configuration(source_set: Option<&str>, written: &str) -> String {
    match source_set {
        Some(set) => {
            let mut chars = written.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase()).into_iter();
            format!("{set}{}", first.chain(chars).collect::<String>())
        }
        None => written.to_owned(),
    }
}

fn dependencies_in(block: &str, source_set: Option<&str>, out: &mut Vec<Declared>) {
    // Constraints set versions, they add nothing.
    let block = without(block, "constraints");
    for c in CALL.captures_iter(&block) {
        if !is_configuration(&c[1]) {
            continue;
        }
        if let Some((notation, platform)) = notation(&c[3]) {
            out.push(Declared {
                configuration: configuration(source_set, &c[1]),
                notation,
                platform,
                target: source_set.map(target),
            });
        }
    }
}

pub(crate) static PLUGIN_ID: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?m)^\s*id\s*\(?\s*["']([^"']+)["']\s*\)?(?:\s+version\s*\(?\s*["']([^"']+)["']\s*\)?)?"#));
pub(crate) static PLUGIN_KOTLIN: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?m)^\s*kotlin\s*\(\s*["']([^"']+)["']\s*\)(?:\s+version\s*\(?\s*["']([^"']+)["']\s*\)?)?"#)
});
pub(crate) static PLUGIN_ALIAS: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?m)^\s*alias\s*\(\s*([a-z][A-Za-z0-9_]*)\.plugins\.([A-Za-z0-9_.]+)\s*\)"));

/// Receivers in a dependency that are no catalog.
const NO_CATALOG: [&str; 4] = ["project", "projects", "rootProject", "kotlin"];

/// The catalog key of an `alias(…)` match.
pub(crate) fn plugin_alias(c: &regex::Captures) -> String {
    catalog::key(&c[1], c[2].trim_end_matches('.'))
}

fn plugins_in(block: &str, out: &mut Vec<PluginNotation>) {
    for c in PLUGIN_ID.captures_iter(block) {
        out.push(PluginNotation::Id { id: c[1].to_owned(), version: c.get(2).map(|v| v.as_str().to_owned()) });
    }
    for c in PLUGIN_KOTLIN.captures_iter(block) {
        out.push(PluginNotation::Id {
            id: format!("org.jetbrains.kotlin.{}", &c[1]),
            version: c.get(2).map(|v| v.as_str().to_owned()),
        });
    }
    for c in PLUGIN_ALIAS.captures_iter(block) {
        out.push(PluginNotation::Catalog(plugin_alias(&c)));
    }
}

static REPO_URL: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"\bmaven\s*(?:\(\s*(?:url\s*=\s*)?(?:uri\s*\(\s*)?|\{[^}]*?\burl\s*=?\s*(?:uri\s*\(\s*)?)["']([^"']+)["']"#)
});
static REPO_NAMED: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(mavenCentral|google|gradlePluginPortal)\s*(?:\(\s*\)|\{)"));

fn repositories_in(block: &str, out: &mut Vec<String>) {
    let mut found: Vec<(usize, String)> =
        REPO_URL.captures_iter(block).map(|c| (c.get(0).unwrap().start(), c[1].to_owned())).collect();
    for c in REPO_NAMED.captures_iter(block) {
        let url = match &c[1] {
            "mavenCentral" => CENTRAL,
            "google" => GOOGLE,
            _ => PLUGIN_PORTAL,
        };
        found.push((c.get(0).unwrap().start(), url.to_owned()));
    }
    found.sort();
    for (_, url) in found {
        if (url.starts_with("https://") || url.starts_with("http://")) && !out.contains(&url) {
            out.push(url);
        }
    }
}

pub(crate) static VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?m)^\s*(?:(?:val|var|def|String|final\s+String)\s+|ext\.|project\.ext\.)(\w+)\s*(?::\s*String\s*)?=\s*["']([^"'$]*)["']"#,
    )
});
pub(crate) static EXTRA: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?:extra\s*\[\s*|set\s*\(\s*)"(\w+)"\s*(?:\]\s*=|,)\s*"([^"$]*)""#));
pub(crate) static EXT_ENTRY: LazyLock<Regex> = LazyLock::new(|| re(r#"(?m)^\s*(\w+)\s*=\s*["']([^"'$]*)["']"#));
static ROOT_NAME: LazyLock<Regex> = LazyLock::new(|| re(r#"rootProject\.name\s*=\s*["']([^"']+)["']"#));
static INCLUDE: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^\s*include\b\s*\(?([^)\n]*)"));
static QUOTED: LazyLock<Regex> = LazyLock::new(|| re(r#"["']([^"']+)["']"#));

pub fn parse(text: &str) -> Script {
    let text = mask_comments(text);
    let mut script = Script::default();
    // The classpath of the build script itself is read apart, in its `buildscript` block.
    for (_, inner) in blocks(&text, "buildscript") {
        for (_, deps, set) in dependency_blocks(inner) {
            dependencies_in(deps, set.as_deref(), &mut script.dependencies);
        }
        for (_, repos) in blocks(inner, "repositories") {
            repositories_in(repos, &mut script.repositories);
        }
    }
    let rest = without(&text, "buildscript");
    for (_, deps, set) in dependency_blocks(&rest) {
        dependencies_in(deps, set.as_deref(), &mut script.dependencies);
    }
    for (_, plugins) in blocks(&without(&rest, "pluginManagement"), "plugins") {
        plugins_in(plugins, &mut script.plugins);
    }
    for (_, management) in blocks(&rest, "pluginManagement") {
        for (_, plugins) in blocks(management, "plugins") {
            plugins_in(plugins, &mut script.managed_plugins);
        }
    }
    for (_, repos) in blocks(&rest, "repositories") {
        repositories_in(repos, &mut script.repositories);
    }
    for c in VARIABLE.captures_iter(&text).chain(EXTRA.captures_iter(&text)) {
        script.variables.insert(c[1].to_owned(), c[2].to_owned());
    }
    for (_, ext) in blocks(&text, "ext") {
        for c in EXT_ENTRY.captures_iter(ext) {
            script.variables.insert(c[1].to_owned(), c[2].to_owned());
        }
    }
    script.root_name = ROOT_NAME.captures(&text).map(|c| c[1].to_owned());
    for c in INCLUDE.captures_iter(&text) {
        script.includes.extend(QUOTED.captures_iter(&c[1]).map(|q| q[1].to_owned()));
    }
    script
}

static REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\$\{\s*(?:project\.|rootProject\.)?(?:ext\.)?(\w+)\s*\}|\$(\w+)"));

/// The variable `text` is made of alone, as in `$name` or `${name}`.
pub fn reference(text: &str) -> Option<String> {
    let c = REFERENCE.captures(text.trim())?;
    (c[0].len() == text.trim().len()).then(|| c.get(1).or(c.get(2)).map_or("", |m| m.as_str()).to_owned())
}

/// `text` with `$name` and `${name}` filled in from `variables`, as far as they are known.
pub fn interpolate(text: &str, variables: &HashMap<String, String>) -> String {
    REFERENCE
        .replace_all(text, |c: &regex::Captures| {
            let name = c.get(1).or(c.get(2)).map_or("", |m| m.as_str());
            variables.get(name).cloned().unwrap_or_else(|| c[0].to_owned())
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KTS: &str = r#"
plugins {
    kotlin("jvm") version "2.2.21"
    id("com.google.devtools.ksp") version "2.2.21-2.0.4" apply false
    alias(libs.plugins.serialization)
    `java-library`
}

val okhttpVersion = "5.1.0"

repositories {
    google {
        mavenContent { includeGroupAndSubgroups("androidx") }
    }
    mavenCentral()
    maven("https://jitpack.io")
    maven { url = uri("https://maven.company.example/releases") }
}

dependencies {
    implementation(project(":core"))
    implementation("com.squareup.okhttp3:okhttp:$okhttpVersion")
    api(libs.guava) // comment "x:y:1"
    implementation(libs.bundles.ktor)
    implementation(platform("org.junit:junit-bom:5.11.0"))
    testImplementation("org.junit.jupiter:junit-jupiter")
    compileOnly(kotlin("reflect"))
    debugImplementation("com.example:debug-tools:1.0@aar")
    ksp("com.example:processor:2.0")
    /* implementation("old:thing:1") */
    constraints {
        implementation("org.slf4j:slf4j-api:2.0.18")
    }
}
"#;

    #[test]
    fn kotlin_dsl() {
        let s = parse(KTS);
        let found: Vec<(&str, &Notation, bool)> =
            s.dependencies.iter().map(|d| (d.configuration.as_str(), &d.notation, d.platform)).collect();
        let module = |g: &str, n: &str, v: Option<&str>| Notation::Module {
            group: g.into(),
            name: n.into(),
            version: v.map(Into::into),
        };
        assert_eq!(
            found,
            [
                ("implementation", &Notation::Project(":core".into()), false),
                ("implementation", &module("com.squareup.okhttp3", "okhttp", Some("$okhttpVersion")), false),
                ("api", &Notation::Catalog("guava".into()), false),
                ("implementation", &Notation::Bundle("ktor".into()), false),
                ("implementation", &module("org.junit", "junit-bom", Some("5.11.0")), true),
                ("testImplementation", &module("org.junit.jupiter", "junit-jupiter", None), false),
                ("compileOnly", &Notation::Kotlin { module: "reflect".into(), version: None }, false),
                ("debugImplementation", &module("com.example", "debug-tools", Some("1.0")), false),
                ("ksp", &module("com.example", "processor", Some("2.0")), false),
            ]
        );
        assert_eq!(
            s.plugins,
            [
                PluginNotation::Id { id: "com.google.devtools.ksp".into(), version: Some("2.2.21-2.0.4".into()) },
                PluginNotation::Id { id: "org.jetbrains.kotlin.jvm".into(), version: Some("2.2.21".into()) },
                PluginNotation::Catalog("serialization".into()),
            ]
        );
        assert_eq!(s.repositories, [GOOGLE, CENTRAL, "https://jitpack.io", "https://maven.company.example/releases"]);
        assert_eq!(interpolate("$okhttpVersion", &s.variables), "5.1.0");
    }

    #[test]
    fn kotlin_multiplatform_source_sets() {
        let s = parse(
            r#"
kotlin {
    sourceSets {
        androidMain.dependencies {
            implementation(libs.ktor.client.android)
        }
        commonMain.dependencies {
            implementation(libs.ktor.client.core)
            compileOnly("org.jetbrains:annotations:24.1.0")
        }
        commonTest.dependencies {
            implementation(libs.kotlin.test)
        }
    }
}

dependencies {
    debugImplementation(libs.compose.uiTooling)
}
"#,
        );
        let targets: Vec<Option<&str>> = s.dependencies.iter().map(|d| d.target.as_deref()).collect();
        assert_eq!(targets, [Some("android"), Some("common"), Some("common"), Some("common"), None]);
        assert_eq!(target("iosArm64Main"), "ios");
        let found: Vec<&str> = s.dependencies.iter().map(|d| d.configuration.as_str()).collect();
        assert_eq!(
            found,
            [
                "androidMainImplementation",
                "commonMainImplementation",
                "commonMainCompileOnly",
                "commonTestImplementation",
                "debugImplementation"
            ]
        );
    }

    #[test]
    fn source_sets_configured_in_blocks() {
        let s = parse(
            r#"
kotlin {
    sourceSets {
        val commonMain by getting {
            dependencies {
                implementation("io.ktor:ktor-client-core:3.5.1")
            }
        }
        named("iosMain") {
            dependencies { implementation("io.ktor:ktor-client-darwin:3.5.1") }
        }
        jvmTest {
            dependencies { implementation("junit:junit:4.13.2") }
        }
    }
}
"#,
        );
        let found: Vec<&str> = s.dependencies.iter().map(|d| d.configuration.as_str()).collect();
        assert_eq!(found, ["commonMainImplementation", "iosMainImplementation", "jvmTestImplementation"]);
        assert!(!is_source_set("sourceSets") && !is_source_set("main") && is_source_set("androidUnitTest"));
    }

    #[test]
    fn groovy_and_settings() {
        let s = parse(
            r#"
buildscript {
    repositories { google() }
    dependencies { classpath 'com.android.tools.build:gradle:8.7.0' }
}
ext {
    lang3 = '3.16.0'
}
dependencies {
    implementation group: 'commons-io', name: 'commons-io', version: '2.16.1'
    implementation "org.apache.commons:commons-lang3:${lang3}"
    testImplementation 'junit:junit:4.13.2'
}
"#,
        );
        assert_eq!(s.dependencies.len(), 4);
        assert_eq!(s.dependencies[0].configuration, "classpath");
        assert_eq!(s.repositories, [GOOGLE]);
        let Notation::Module { version, .. } = &s.dependencies[2].notation else { panic!() };
        assert_eq!(interpolate(version.as_deref().unwrap(), &s.variables), "3.16.0");

        let settings = parse("rootProject.name = \"shop\"\ninclude(\":app\", \":core\")\ninclude ':libs:util'\n");
        assert_eq!(settings.root_name.as_deref(), Some("shop"));
        assert_eq!(settings.includes, [":app", ":core", ":libs:util"]);
    }
}
