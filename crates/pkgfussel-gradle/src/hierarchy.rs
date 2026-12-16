//! Which platforms of a Kotlin Multiplatform module get the dependencies of which: `ios` gets
//! those of `apple`, `native` and `common`. Read from the targets the script declares, its own
//! `dependsOn`, its hierarchy template, else Kotlin's default template.

use crate::project;
use crate::script::{self, closing, enclosing, source_set_at};
use pkgfussel_core::Platform;
use regex::Regex;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::LazyLock;

/// Target functions and the platform they add.
const TARGETS: &[(&str, &str)] = &[
    ("androidTarget", "android"),
    ("androidLibrary", "android"),
    ("android", "android"),
    ("jvm", "jvm"),
    ("js", "js"),
    ("wasmJs", "wasm"),
    ("wasmWasi", "wasm"),
    ("iosX64", "ios"),
    ("iosArm64", "ios"),
    ("iosSimulatorArm64", "ios"),
    ("macosX64", "macos"),
    ("macosArm64", "macos"),
    ("tvosX64", "tvos"),
    ("tvosArm64", "tvos"),
    ("tvosSimulatorArm64", "tvos"),
    ("watchosX64", "watchos"),
    ("watchosArm32", "watchos"),
    ("watchosArm64", "watchos"),
    ("watchosSimulatorArm64", "watchos"),
    ("watchosDeviceArm64", "watchos"),
    ("linuxX64", "linux"),
    ("linuxArm64", "linux"),
    ("mingwX64", "mingw"),
];

/// The groups of Kotlin's default template and what they hold.
const DEFAULT_GROUPS: &[(&str, &[&str])] =
    &[("apple", &["ios", "macos", "tvos", "watchos"]), ("native", &["apple", "linux", "mingw"])];

/// The order platforms are listed in, the rest after them by name.
const ORDER: &[&str] = &[
    "common", "android", "jvm", "desktop", "native", "apple", "ios", "macos", "tvos", "watchos", "linux", "mingw",
    "js", "wasm",
];

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

static TARGET_CALL: LazyLock<Regex> = LazyLock::new(|| re(r#"(?:^|[^\w.])([a-z]\w*)\s*(?:\(\s*(?:"(\w+)")?|\{)"#));
static DEPENDS_ON: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?:(\w+)(?:\s*\.\s*get\s*\(\s*\))?\s*\.\s*)?dependsOn\s*\(?\s*(?:sourceSets\s*\.\s*)?(?:(?:getByName|named)\s*\(\s*"(\w+)"\s*\)|(\w+))"#,
    )
});
static GROUP: LazyLock<Regex> = LazyLock::new(|| re(r#"\bgroup\s*\(\s*"(\w+)"\s*\)\s*\{"#));
static WITH: LazyLock<Regex> = LazyLock::new(|| re(r"\bwith([A-Z]\w*)\s*\("));

/// `withAndroidTarget` → `android`, `withIos` → `ios`, `withWasmJs` → `wasm`.
fn member(with: &str) -> String {
    let name = with.trim_end_matches("Target").to_ascii_lowercase();
    if name.starts_with("wasm") { "wasm".to_owned() } else { name }
}

/// The platforms of the module in `dir`; empty when it is no multiplatform module.
/// The platforms of the project in `dir`, as its script and the convention scripts it applies set
/// them.
pub fn platforms(dir: &Path) -> Vec<Platform> {
    let text = project::first(dir, &project::BUILD)
        .into_iter()
        .chain(crate::convention::applied(dir))
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .collect::<Vec<_>>()
        .join("\n");
    of(&script::mask_comments(&text))
}

pub fn of(masked: &str) -> Vec<Platform> {
    let kotlin: Vec<(usize, &str)> = script::blocks(masked, "kotlin");
    let mut leaves: BTreeSet<String> = BTreeSet::new();
    for (start, inner) in &kotlin {
        for c in TARGET_CALL.captures_iter(inner) {
            // Only calls right in `kotlin { }`, not those nested in other blocks.
            let at = start + c.get(1).expect("name").start();
            if enclosing(masked, at) != Some(start - 1) {
                continue;
            }
            if let Some((_, platform)) = TARGETS.iter().find(|(f, _)| *f == &c[1]) {
                let named = c.get(2).map(|n| script::target(n.as_str())).filter(|n| !n.is_empty());
                leaves.insert(named.unwrap_or_else(|| (*platform).to_owned()));
            }
        }
    }
    let sets: Vec<String> = script::dependency_blocks(masked).into_iter().filter_map(|(_, _, s)| s).collect();
    if leaves.is_empty() && sets.is_empty() {
        return Vec::new();
    }
    leaves.extend(sets.iter().map(|s| script::target(s)));

    let mut parents: HashMap<String, BTreeSet<String>> = HashMap::new();
    let edge = |child: &str, parent: &str, parents: &mut HashMap<String, BTreeSet<String>>| {
        let (child, parent) = (script::target(child), script::target(parent));
        if !child.is_empty() && !parent.is_empty() && child != parent {
            parents.entry(child).or_default().insert(parent.clone());
            parents.entry(parent).or_default();
        }
    };

    // The script's own `dependsOn`, `this` and a missing receiver meaning the block it is in.
    let mut own = false;
    for c in DEPENDS_ON.captures_iter(masked) {
        let around = enclosing(masked, c.get(0).expect("match").start()).and_then(|b| source_set_at(masked, b));
        let parent =
            c.get(2).or(c.get(3)).map(|m| m.as_str()).filter(|p| *p != "this").map(str::to_owned).or(around.clone());
        let child = match c.get(1).map(|m| m.as_str()) {
            Some(receiver) => Some(receiver.to_owned()),
            None => around,
        };
        if let (Some(child), Some(parent)) = (child, parent)
            && script::is_source_set(&child)
            && script::is_source_set(&parent)
        {
            own = true;
            edge(&child, &parent, &mut parents);
        }
    }

    // A template of the script's own: its groups, nested in each other.
    let custom = masked.contains("applyHierarchyTemplate") && !masked.contains("KotlinHierarchyTemplate.default");
    for c in GROUP.captures_iter(masked) {
        let open = c.get(0).expect("match").end();
        let name = c[1].to_owned();
        let Some(end) = closing(masked, open) else { continue };
        let mut outer = enclosing(masked, open - 1);
        let parent = loop {
            let Some(brace) = outer else { break "common".to_owned() };
            let head = &masked[masked[..brace].rfind('\n').map_or(0, |i| i + 1)..brace];
            if let Some(g) = GROUP.captures(&masked[masked[..brace].rfind('\n').map_or(0, |i| i + 1)..=brace]) {
                break g[1].to_owned();
            }
            if head.trim_end().ends_with("common") {
                break "common".to_owned();
            }
            outer = enclosing(masked, brace);
        };
        parents.entry(name.clone()).or_default().insert(parent);
        let inner = &masked[open..end];
        for w in WITH.captures_iter(inner) {
            // Members of nested groups belong to those.
            let at = open + w.get(0).expect("match").start();
            if enclosing(masked, at) == Some(open - 1) {
                let platform = member(&w[1]);
                leaves.insert(platform.clone());
                parents.entry(platform).or_default().insert(name.clone());
            }
        }
    }

    // Kotlin's default template, unless the script set its own hierarchy.
    if !custom && (!own || masked.contains("applyDefaultHierarchyTemplate")) {
        for (group, members) in DEFAULT_GROUPS {
            let present: Vec<&str> =
                members.iter().copied().filter(|m| leaves.contains(*m) || parents.contains_key(*m)).collect();
            if !present.is_empty() {
                for m in present {
                    parents.entry(m.to_owned()).or_default().insert((*group).to_owned());
                }
                parents.entry((*group).to_owned()).or_default();
            }
        }
    }

    for leaf in &leaves {
        parents.entry(leaf.clone()).or_default();
    }
    parents.remove("common");
    for list in parents.values_mut() {
        if list.is_empty() {
            list.insert("common".to_owned());
        }
    }

    // Parents before children, from `common` down.
    let rank = |p: &str| ORDER.iter().position(|o| *o == p).unwrap_or(ORDER.len());
    let mut out = vec![Platform { name: "common".to_owned(), parents: Vec::new() }];
    let mut rest: Vec<(String, BTreeSet<String>)> = parents.into_iter().collect();
    rest.sort_by(|a, b| rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.0.cmp(&b.0)));
    while !rest.is_empty() {
        let Some(i) = rest.iter().position(|(_, ps)| ps.iter().all(|p| out.iter().any(|o| &o.name == p))) else {
            // A loop: the rest as it is.
            out.extend(rest.drain(..).map(|(name, ps)| Platform { name, parents: ps.into_iter().collect() }));
            break;
        };
        let (name, ps) = rest.remove(i);
        out.push(Platform { name, parents: ps.into_iter().collect() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(script: &str) -> Vec<(String, Vec<String>)> {
        of(&script::mask_comments(script)).into_iter().map(|p| (p.name, p.parents)).collect()
    }

    fn entry(name: &str, parents: &[&str]) -> (String, Vec<String>) {
        (name.to_owned(), parents.iter().map(|p| (*p).to_owned()).collect())
    }

    #[test]
    fn the_default_template() {
        let found = tree(
            r#"
kotlin {
    androidTarget { }
    listOf(iosArm64(), iosSimulatorArm64()).forEach { it.binaries.framework { } }
    jvm("desktop")
    sourceSets {
        commonMain.dependencies { implementation("a:b:1") }
    }
}
android { compileSdk = 36 }
"#,
        );
        assert_eq!(
            found,
            [
                entry("common", &[]),
                entry("android", &["common"]),
                entry("desktop", &["common"]),
                entry("native", &["common"]),
                entry("apple", &["native"]),
                entry("ios", &["apple"]),
            ]
        );
    }

    #[test]
    fn source_sets_of_its_own() {
        let found = tree(
            r#"
kotlin {
    androidTarget()
    iosArm64()
    sourceSets {
        val mobileMain by creating {
            dependsOn(commonMain.get())
        }
        androidMain.get().dependsOn(mobileMain)
        val iosMain by getting {
            dependsOn(mobileMain)
        }
    }
}
"#,
        );
        assert_eq!(
            found,
            [
                entry("common", &[]),
                entry("mobile", &["common"]),
                entry("android", &["mobile"]),
                entry("ios", &["mobile"])
            ]
        );
    }

    #[test]
    fn a_template_of_its_own() {
        let found = tree(
            r#"
kotlin {
    applyDefaultHierarchyTemplate {
        common {
            group("mobile") {
                withAndroidTarget()
                withIos()
            }
        }
    }
    androidTarget()
    iosArm64()
}
"#,
        );
        assert_eq!(
            found,
            [
                entry("common", &[]),
                entry("native", &["common"]),
                entry("apple", &["native"]),
                entry("mobile", &["common"]),
                entry("android", &["mobile"]),
                entry("ios", &["apple", "mobile"]),
            ]
        );
    }

    #[test]
    fn no_multiplatform() {
        assert!(tree("plugins { java }\ndependencies { implementation(\"a:b:1\") }\n").is_empty());
    }
}
