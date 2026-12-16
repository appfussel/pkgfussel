//! The Java Gradle runs on. Gradle starts on `JAVA_HOME` or the `java` in PATH, and an older Gradle
//! fails on a Java newer than it knows; then an installed JDK it supports is picked instead.

use crate::project;
use pkgfussel_core::{Error, JavaChoice, Jdk, Result};
use std::path::{Path, PathBuf};

/// From which Gradle version on it runs on which Java.
const SUPPORTED: &[((u32, u32), u32)] = &[
    ((5, 0), 11),
    ((5, 4), 12),
    ((6, 0), 13),
    ((6, 3), 14),
    ((6, 7), 15),
    ((7, 0), 16),
    ((7, 3), 17),
    ((7, 5), 18),
    ((7, 6), 19),
    ((8, 3), 20),
    ((8, 5), 21),
    ((8, 8), 22),
    ((8, 10), 23),
    ((8, 14), 24),
    ((9, 1), 25),
    ((9, 9), 27),
];

/// The newest Java Gradle `version` runs on.
fn newest_for(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '-']).map(|p| p.parse::<u32>().ok());
    let release = (parts.next()??, parts.next().flatten().unwrap_or(0));
    SUPPORTED.iter().rev().find(|(from, _)| *from <= release).map(|(_, java)| *java)
}

/// `17.0.2` → 17, `1.8.0_402` → 8.
fn feature(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '_', '+', '-']);
    match parts.next()?.parse().ok()? {
        1 => parts.next()?.parse().ok(),
        major => Some(major),
    }
}

/// The JDK at `home`, from its `release` file.
pub fn jdk(home: &Path) -> Option<Jdk> {
    let text = std::fs::read_to_string(home.join("release")).ok()?;
    let value = |key: &str| {
        text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(|v| v.trim().trim_matches('"').to_owned())
    };
    let version = value("JAVA_VERSION")?;
    Some(Jdk {
        home: home.to_string_lossy().into_owned(),
        feature: feature(&version)?,
        version,
        vendor: value("IMPLEMENTOR").unwrap_or_default(),
    })
}

/// The JDK at `path`: its folder, its `bin` or its `java`.
pub fn at(path: &Path) -> Result<Jdk> {
    let home = path
        .ancestors()
        .take(3)
        .find(|p| p.join("release").is_file())
        .ok_or_else(|| Error::invalid(format!("{} is no JDK: it has no release file", path.display())))?;
    if !home.join("bin").join(if cfg!(windows) { "java.exe" } else { "java" }).is_file() {
        return Err(Error::invalid(format!("{} has no bin/java", home.display())));
    }
    jdk(home).ok_or_else(|| Error::invalid(format!("{} does not say its Java version", home.display())))
}

/// The JDK Gradle would start on now.
fn default_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("JAVA_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(home));
    }
    let java = which("java")?;
    let real = dunce::canonicalize(java).ok()?;
    Some(real.parent()?.parent()?.to_path_buf())
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let name = if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    std::env::split_paths(&path).map(|dir| dir.join(&name)).find(|p| p.is_file())
}

/// Vendors' folders under Program Files on Windows, each with a folder per JDK.
const WINDOWS_VENDORS: [&str; 12] = [
    "Java",
    "Eclipse Adoptium",
    "Eclipse Foundation",
    "AdoptOpenJDK",
    "Microsoft",
    "Zulu",
    "Amazon Corretto",
    "BellSoft",
    "Semeru",
    "RedHat",
    "OpenJDK",
    "GraalVM",
];

/// Folders with JDKs in them on Windows, and JDKs Android Studio brings, from the environment's
/// `ProgramFiles`, `ProgramFiles(x86)`, `LOCALAPPDATA` and the user's home.
fn windows_places(env: impl Fn(&str) -> Option<PathBuf>, home: Option<&Path>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut folders = Vec::new();
    let mut homes = Vec::new();
    let programs: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(&env)
        .chain(env("LOCALAPPDATA").map(|l| l.join("Programs")))
        .collect();
    for dir in &programs {
        folders.extend(WINDOWS_VENDORS.map(|v| dir.join(v)));
        homes.push(dir.join("Android").join("Android Studio").join("jbr"));
        homes.push(dir.join("Android Studio").join("jbr"));
    }
    if let Some(home) = home {
        // Scoop keeps each JDK under apps, the one in use linked as `current`.
        let apps = home.join("scoop").join("apps");
        homes.extend(std::fs::read_dir(apps).into_iter().flatten().flatten().map(|e| e.path().join("current")));
    }
    (folders, homes)
}

/// JDKs where they are usually installed: by the system, IntelliJ, Gradle's toolchains, SDKMAN and
/// Android Studio, on Windows also by the vendors' installers and Scoop; newest first, each once.
pub fn installed() -> Vec<Jdk> {
    let mut folders = vec![PathBuf::from("/usr/lib/jvm")];
    let home = dirs::home_dir();
    if let Some(home) = &home {
        folders.extend([".jdks", ".sdkman/candidates/java"].map(|f| home.join(f)));
    }
    folders.extend(crate::cache::user_home().map(|h| h.join("jdks")));
    let mut homes: Vec<PathBuf> = vec![PathBuf::from("/opt/android-studio/jbr")];
    if cfg!(windows) {
        let (more, jbrs) = windows_places(|k| std::env::var_os(k).map(PathBuf::from), home.as_deref());
        folders.extend(more);
        homes.extend(jbrs);
    }
    found_in(&folders, homes)
}

/// The JDKs in `folders`, one folder per JDK, and at `homes`.
fn found_in(folders: &[PathBuf], homes: Vec<PathBuf>) -> Vec<Jdk> {
    let homes =
        folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|e| e.path()).chain(homes);
    let mut seen = std::collections::HashSet::new();
    let mut found: Vec<Jdk> = homes
        .filter(|h| h.join("release").is_file())
        // `default` and `current` links name one JDK twice.
        .filter(|h| seen.insert(dunce::canonicalize(h).unwrap_or_else(|_| h.clone())))
        .filter_map(|h| jdk(&h))
        .collect();
    found.sort_by(|a, b| b.feature.cmp(&a.feature).then_with(|| a.home.cmp(&b.home)));
    found
}

/// Whether the build sets its Java itself, in its own or the user's gradle.properties.
fn chosen_by_build(root: &Path) -> bool {
    let sets = |file: PathBuf| {
        std::fs::read_to_string(file)
            .is_ok_and(|t| t.lines().any(|l| l.trim_start().starts_with("org.gradle.java.home")))
    };
    sets(root.join("gradle.properties")) || crate::cache::user_home().is_some_and(|h| sets(h.join("gradle.properties")))
}

/// The newest of `installed` that `newest` allows and Gradle still runs on, unless `current` fits.
fn choose(newest: u32, oldest: u32, current: Option<u32>, installed: &[Jdk]) -> Option<&Jdk> {
    if current.is_some_and(|v| v <= newest && v >= oldest) {
        return None;
    }
    installed.iter().filter(|j| (oldest..=newest).contains(&j.feature)).max_by_key(|j| j.feature)
}

/// The Javas the build can run on, and which one it runs on when none is chosen.
pub fn choice(root: &Path) -> JavaChoice {
    let installed = installed();
    let default = default_home().and_then(|h| jdk(&h));
    let gradle = project::wrapper_version(root);
    let newest = gradle.as_deref().and_then(newest_for);
    let set_by_build = chosen_by_build(root);
    let automatic = match (&gradle, newest) {
        (Some(version), Some(newest)) if !set_by_build => {
            let oldest = if version.split('.').next().and_then(|m| m.parse::<u32>().ok()) >= Some(9) { 17 } else { 8 };
            choose(newest, oldest, default.as_ref().map(|j| j.feature), &installed).cloned()
        }
        _ => None,
    }
    .or_else(|| default.clone());
    JavaChoice { installed, default, automatic, gradle, newest, set_by_build }
}

/// The JDK to run the build's Gradle on, when the one it would pick is not supported by it.
pub fn home(root: &Path) -> Option<String> {
    let choice = choice(root);
    let automatic = choice.automatic?;
    (choice.default.as_ref() != Some(&automatic)).then_some(automatic.home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jdks_where_windows_has_them() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        let jdks = [
            ("Program Files/Eclipse Adoptium/jdk-21.0.5.11-hotspot", "21.0.5"),
            ("Program Files/Android/Android Studio/jbr", "21.0.6"),
            ("Program Files (x86)/Java/jre1.8.0_431", "1.8.0_431"),
            ("Local/Programs/Microsoft/jdk-17.0.13.11-hotspot", "17.0.13"),
            ("Home/scoop/apps/temurin25-jdk/current", "25.0.1"),
        ];
        for (path, version) in jdks {
            std::fs::create_dir_all(at(path)).unwrap();
            std::fs::write(at(path).join("release"), format!("JAVA_VERSION=\"{version}\"\n")).unwrap();
        }
        let env = |k: &str| match k {
            "ProgramFiles" => Some(at("Program Files")),
            "ProgramFiles(x86)" => Some(at("Program Files (x86)")),
            "LOCALAPPDATA" => Some(at("Local")),
            _ => None,
        };
        let (folders, homes) = windows_places(env, Some(&at("Home")));
        let found: Vec<(u32, String)> = found_in(&folders, homes)
            .into_iter()
            .map(|j| (j.feature, j.home.strip_prefix(&*dir.path().to_string_lossy()).unwrap().replace('\\', "/")))
            .collect();
        assert_eq!(
            found,
            [
                (25, "/Home/scoop/apps/temurin25-jdk/current".to_owned()),
                (21, "/Program Files/Android/Android Studio/jbr".to_owned()),
                (21, "/Program Files/Eclipse Adoptium/jdk-21.0.5.11-hotspot".to_owned()),
                (17, "/Local/Programs/Microsoft/jdk-17.0.13.11-hotspot".to_owned()),
                (8, "/Program Files (x86)/Java/jre1.8.0_431".to_owned()),
            ]
        );
    }

    #[test]
    fn newest_java_per_gradle_version() {
        assert_eq!(newest_for("9.3.1"), Some(25));
        assert_eq!(newest_for("9.9.3"), Some(27));
        assert_eq!(newest_for("8.14"), Some(24));
        assert_eq!(newest_for("8.7-rc-1"), Some(21));
        assert_eq!(newest_for("4.10"), None);
    }

    #[test]
    fn versions_of_release_files() {
        assert_eq!(feature("27.0.1.0.3"), Some(27));
        assert_eq!(feature("21"), Some(21));
        assert_eq!(feature("1.8.0_402"), Some(8));
    }

    #[test]
    fn picks_the_newest_supported_jdk() {
        let jdk = |feature: u32| Jdk {
            home: feature.to_string(),
            version: feature.to_string(),
            feature,
            vendor: String::new(),
        };
        let installed = [jdk(27), jdk(24), jdk(21)];
        let home = |j: Option<&Jdk>| j.map(|j| j.home.clone());
        assert_eq!(home(choose(25, 17, Some(27), &installed)), Some("24".to_owned()));
        assert_eq!(home(choose(25, 17, None, &installed)), Some("24".to_owned()));
        assert_eq!(home(choose(25, 17, Some(21), &installed)), None);
        assert_eq!(home(choose(16, 8, Some(27), &installed)), None);
    }

    #[test]
    fn a_jdk_by_its_folder_bin_or_java() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("jdk-21");
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin/java"), "").unwrap();
        std::fs::write(home.join("release"), "IMPLEMENTOR=\"Eclipse Adoptium\"\nJAVA_VERSION=\"21.0.5\"\n").unwrap();
        for path in [home.clone(), home.join("bin"), home.join("bin/java")] {
            let jdk = at(&path).unwrap();
            assert_eq!((jdk.feature, jdk.version.as_str(), jdk.vendor.as_str()), (21, "21.0.5", "Eclipse Adoptium"));
        }
        assert!(at(dir.path()).is_err());
    }
}
