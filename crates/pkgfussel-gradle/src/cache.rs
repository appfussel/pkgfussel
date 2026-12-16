//! Gradle's cache of downloaded modules: `~/.gradle/caches/modules-2/files-2.1/<group>/<name>/<version>/<hash>/`.
//! A module counts as installed once its version is in there.

use pkgfussel_maven::pom::Pom;
use pkgfussel_maven::version::{Requirement, Version};
use std::path::PathBuf;

/// `GRADLE_USER_HOME`, else ~/.gradle.
pub fn user_home() -> Option<PathBuf> {
    std::env::var_os("GRADLE_USER_HOME").map(PathBuf::from).or_else(|| Some(dirs::home_dir()?.join(".gradle")))
}

fn module_dir(group: &str, name: &str) -> Option<PathBuf> {
    Some(user_home()?.join("caches/modules-2/files-2.1").join(group).join(name))
}

/// The files of one version, from every hash folder.
pub fn files(group: &str, name: &str, version: &str) -> Vec<PathBuf> {
    let Some(dir) = module_dir(group, name) else { return Vec::new() };
    let Ok(hashes) = std::fs::read_dir(dir.join(version)) else { return Vec::new() };
    hashes
        .flatten()
        .filter_map(|h| std::fs::read_dir(h.path()).ok())
        .flat_map(|f| f.flatten().map(|e| e.path()))
        .collect()
}

/// The version `declared` resolves to, when it is in the cache.
pub fn installed(group: &str, name: &str, declared: &str) -> Option<String> {
    let requirement = Requirement::parse(declared)?;
    if let Requirement::Soft(v) = &requirement {
        return (!files(group, name, &v.text).is_empty()).then(|| v.text.clone());
    }
    std::fs::read_dir(module_dir(group, name)?)
        .ok()?
        .filter_map(|e| Version::parse(&e.ok()?.file_name().to_string_lossy()))
        .filter(|v| requirement.matches(v) && !files(group, name, &v.text).is_empty())
        .max()
        .map(|v| v.text)
}

/// Like [`installed`], also when Gradle only kept the platform's part of a Kotlin Multiplatform
/// module, like `ui-tooling-android` for `ui-tooling`.
pub fn installed_for_platform(group: &str, name: &str, declared: &str) -> Option<String> {
    installed(group, name, declared).or_else(|| {
        ["jvm", "android", "desktop"].iter().find_map(|p| installed(group, &format!("{name}-{p}"), declared))
    })
}

/// The folders of a module in Gradle's metadata cache, one per cache layout.
fn descriptor_dirs(group: &str, name: &str) -> Vec<PathBuf> {
    let Some(caches) = user_home().map(|h| h.join("caches/modules-2")) else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(caches) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("metadata-"))
        .map(|e| e.path().join("descriptors").join(group).join(name))
        .filter(|d| d.is_dir())
        .collect()
}

/// What Gradle knows of a version it resolved: a module of only metadata, like a plugin marker,
/// has no files of its own, only this.
fn descriptor(group: &str, name: &str, version: &str) -> Option<PathBuf> {
    descriptor_dirs(group, name)
        .into_iter()
        .filter_map(|d| std::fs::read_dir(d.join(version)).ok())
        .flatten()
        .flatten()
        .map(|h| h.path().join("descriptor.bin"))
        .find(|f| f.is_file())
}

/// The strings of a descriptor, in order. Gradle writes each with its length plus one ahead, in
/// six bits of a byte with the high bit set (and the rest in the next byte when the 0x40 bit is set).
fn strings(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let (len, start) = match (b & 0x80 != 0, b & 0x40 != 0, bytes.get(i + 1)) {
            (true, false, _) => (usize::from(b & 0x3f), i + 1),
            (true, true, Some(next)) => (usize::from(b & 0x3f) | usize::from(next & 0x7f) << 6, i + 2),
            _ => (0, i + 1),
        };
        let end = start + len.saturating_sub(1);
        match bytes.get(start..end) {
            Some(text) if len > 1 && text.iter().all(|c| (0x20..0x7f).contains(c)) => {
                out.push(String::from_utf8_lossy(text).into_owned());
                i = end;
            }
            _ => i += 1,
        }
    }
    out
}

/// The module a plugin marker stands for: the first dependency in its descriptor, after its own
/// coordinates and attributes like `org.gradle.status`.
fn marker_module(bytes: &[u8]) -> Option<(String, String, String)> {
    let strings = strings(bytes);
    let is_version = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    strings.windows(3).skip(3).find_map(|w| {
        (!w[0].starts_with("org.gradle.") && !is_version(&w[0]) && !is_version(&w[1]) && is_version(&w[2]))
            .then(|| (w[0].clone(), w[1].clone(), w[2].clone()))
    })
}

/// The module the plugin marker `group:name` at `version` stands for, from its pom or Gradle's
/// descriptor of it.
pub fn marker_target(group: &str, name: &str, version: &str) -> Option<(String, String, String)> {
    if let Some(pom) = pom(group, name, version) {
        let dep = pom.dependencies.first()?;
        return Some((dep.group.clone(), dep.artifact.clone(), dep.version.clone()?));
    }
    descriptor(group, name, version).and_then(|f| std::fs::read(f).ok()).and_then(|b| marker_module(&b))
}

/// Whether Gradle resolved this version of a plugin marker and has the plugin itself.
fn marker_resolved(group: &str, name: &str, version: &str) -> bool {
    if !files(group, name, version).is_empty() {
        return true;
    }
    let Some(bytes) = descriptor(group, name, version).and_then(|f| std::fs::read(f).ok()) else { return false };
    match marker_module(&bytes) {
        Some((g, n, v)) => !files(&g, &n, &v).is_empty(),
        None => true,
    }
}

/// The version `declared` of a plugin resolves to, when Gradle has it. Its marker is a pom only,
/// which Gradle keeps in its metadata cache, not with the files.
pub fn plugin_installed(id: &str, declared: &str) -> Option<String> {
    let name = format!("{id}.gradle.plugin");
    let requirement = Requirement::parse(declared)?;
    if let Requirement::Soft(v) = &requirement {
        return marker_resolved(id, &name, &v.text).then(|| v.text.clone());
    }
    let mut dirs = descriptor_dirs(id, &name);
    dirs.extend(module_dir(id, &name));
    dirs.iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .filter_map(|e| Version::parse(&e.ok()?.file_name().to_string_lossy()))
        .filter(|v| requirement.matches(v) && marker_resolved(id, &name, &v.text))
        .max()
        .map(|v| v.text)
}

/// The pom of a cached version, else the one in Maven's local repository.
pub fn pom(group: &str, name: &str, version: &str) -> Option<Pom> {
    let file = format!("{name}-{version}.pom");
    files(group, name, version)
        .into_iter()
        .find(|f| f.file_name().is_some_and(|n| n == file.as_str()))
        .and_then(|f| Pom::read(&f).ok())
        .or_else(|| pkgfussel_maven::pom::local_pom(group, name, version))
}

/// A dependency as Gradle's module metadata names it.
pub struct Requested {
    pub name: String,
    pub version: String,
    /// `group:name`, either may be `*`.
    pub excludes: Vec<String>,
}

fn text(value: &serde_json::Value, key: &str) -> String {
    value.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_owned()
}

/// The suffixes of a Kotlin Multiplatform module's platform parts, the preferred first.
fn suffixes(android: bool) -> [&'static str; 3] {
    if android { ["android", "jvm", "desktop"] } else { ["jvm", "desktop", "android"] }
}

/// The platform part of a multiplatform module that is in the cache, like `ktor-http-jvm` for
/// `ktor-http`: Gradle keeps the part it used, and only metadata for the module itself.
pub fn variant(group: &str, name: &str, version: &str, android: bool) -> Option<String> {
    suffixes(android).iter().map(|s| format!("{name}-{s}")).find(|n| !files(group, n, version).is_empty())
}

/// The jar or aar of a cached version.
pub fn artifact(group: &str, name: &str, version: &str) -> Option<PathBuf> {
    let names = [format!("{name}-{version}.jar"), format!("{name}-{version}.aar")];
    files(group, name, version)
        .into_iter()
        .find(|f| f.file_name().is_some_and(|n| names.iter().any(|x| n == x.as_str())))
}

/// What a module needs at runtime, from its Gradle module metadata (`.module`), which Gradle reads
/// instead of the pom when a module has one: the Android variant for an Android project, else the
/// JVM one. A variant that lives elsewhere, like Kotlin's `-jvm` modules, counts as a dependency on
/// that module.
pub fn metadata(group: &str, name: &str, version: &str, android: bool) -> Option<Vec<Requested>> {
    let file = format!("{name}-{version}.module");
    let path = files(group, name, version).into_iter().find(|f| f.file_name().is_some_and(|n| n == file.as_str()))?;
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let attribute =
        |v: &serde_json::Value, key: &str| text(v.get("attributes").unwrap_or(&serde_json::Value::Null), key);
    let variants = json.get("variants")?.as_array()?;
    let variant = variants
        .iter()
        .filter(|v| {
            attribute(v, "org.gradle.usage") == "java-runtime"
                && matches!(attribute(v, "org.gradle.category").as_str(), "" | "library")
                && matches!(attribute(v, "org.jetbrains.kotlin.platform.type").as_str(), "" | "jvm" | "androidJvm")
                && (android || attribute(v, "org.gradle.jvm.environment") != "android")
        })
        .max_by_key(|v| match attribute(v, "org.gradle.jvm.environment").as_str() {
            "android" if android => 2,
            "standard-jvm" => 1,
            _ => 0,
        })?;
    if let Some(at) = variant.get("available-at") {
        let name = format!("{}:{}", text(at, "group"), text(at, "module"));
        return Some(vec![Requested { name, version: text(at, "version"), excludes: Vec::new() }]);
    }
    let deps = variant.get("dependencies").and_then(|d| d.as_array()).cloned().unwrap_or_default();
    Some(
        deps.iter()
            .map(|d| {
                let v = d.get("version").unwrap_or(&serde_json::Value::Null);
                let version = ["strictly", "requires", "prefer"]
                    .iter()
                    .map(|k| text(v, k))
                    .find(|t| !t.is_empty())
                    .unwrap_or_default();
                let excludes = d
                    .get("excludes")
                    .and_then(|e| e.as_array())
                    .map(|e| e.iter().map(|x| format!("{}:{}", text(x, "group"), text(x, "module"))).collect())
                    .unwrap_or_default();
                Requested { name: format!("{}:{}", text(d, "group"), text(d, "module")), version, excludes }
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start of a real marker's descriptor.
    const MARKER: &[u8] = b"\x02\x98com.android.application\xa6com.android.application.gradle.plugin\x869.5.3\x01\x92org.gradle.status\x01\x88release\x80\x01\x00\x98com.android.tools.build\x87gradle\x869.5.3\x81\x81\x00\x80";

    #[test]
    fn a_marker_names_its_plugin() {
        assert_eq!(
            &strings(MARKER)[..4],
            ["com.android.application", "com.android.application.gradle.plugin", "9.5.3", "org.gradle.status"]
        );
        assert_eq!(
            marker_module(MARKER),
            Some(("com.android.tools.build".to_owned(), "gradle".to_owned(), "9.5.3".to_owned()))
        );
    }
}
