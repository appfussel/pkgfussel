//! crates.io: versions from the sparse index, details from the API, release notes from GitHub.

use futures_util::{StreamExt, stream};
use pkgfussel_core::{
    Net, Package, PackageDetails, PackageStatus, ReleaseNotes, Result, SearchHit, Source, UpdateKind, UpdateReport,
    VersionInfo, compatible, notes, query_text,
};
use semver::{Version, VersionReq};
use serde::Deserialize;
use std::path::PathBuf;

/// Index requests running at once.
const PARALLEL: usize = 16;
const INDEX: &str = "https://index.crates.io";
const API: &str = "https://crates.io/api/v1/crates";

/// One line of the index: a published version.
#[derive(Deserialize)]
struct Line {
    vers: String,
    #[serde(default)]
    yanked: bool,
}

/// The published versions of a crate, newest last.
struct Versions(Vec<(Version, bool)>);

impl Versions {
    fn parse(text: &str) -> Self {
        let mut all: Vec<(Version, bool)> = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Line>(l).ok())
            .filter_map(|l| Some((Version::parse(&l.vers).ok()?, l.yanked)))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        Self(all)
    }

    fn available(&self) -> impl Iterator<Item = &Version> {
        self.0.iter().filter(|(_, yanked)| !yanked).map(|(v, _)| v)
    }

    /// The newest release; a pre-release only when there is nothing else.
    fn latest(&self) -> Option<&Version> {
        self.available().filter(|v| v.pre.is_empty()).max().or_else(|| self.available().max())
    }

    fn yanked(&self, version: &str) -> bool {
        self.0.iter().any(|(v, yanked)| *yanked && v.to_string() == version)
    }
}

/// The index path of a crate: `se/rd/serde`, `3/s/syn`, `2/io`, `1/a`.
fn index_url(name: &str) -> String {
    let name = name.to_lowercase();
    let prefix = match name.len() {
        1 => "1".to_owned(),
        2 => "2".to_owned(),
        3 => format!("3/{}", &name[..1]),
        _ => format!("{}/{}", &name[..2], &name[2..4]),
    };
    format!("{INDEX}/{prefix}/{name}")
}

/// The published versions of a crate that are not yanked.
pub(crate) async fn published(net: &Net, name: &str) -> Option<Vec<Version>> {
    let (versions, _) = versions(net, name, false).await.ok()?;
    Some(versions.available().cloned().collect())
}

async fn versions(net: &Net, name: &str, refresh: bool) -> Result<(Versions, bool)> {
    let fetched = net.get(&index_url(name), "text/plain", None, refresh).await?;
    Ok((Versions::parse(&String::from_utf8_lossy(&fetched.body)), fetched.stale))
}

fn parts(v: &Version) -> [u64; 3] {
    [v.major, v.minor, v.patch]
}

pub fn update_kind(from: &Version, to: &Version) -> UpdateKind {
    if to <= from { UpdateKind::None } else { UpdateKind::between(parts(from), parts(to)) }
}

fn status_of(package: &Package, range: &str, versions: &Versions) -> PackageStatus {
    let latest = versions.latest().cloned();
    // A bare version is a caret requirement in Cargo, and the semver crate reads it the same.
    let req = VersionReq::parse(range).ok();
    let wanted = req.as_ref().and_then(|r| versions.available().filter(|v| r.matches(v)).max().cloned());
    let installed = package.installed.as_deref().and_then(|v| Version::parse(v).ok());
    let base =
        installed.clone().or_else(|| req.as_ref().and_then(|r| versions.available().find(|v| r.matches(v)).cloned()));
    let kind = |to: &Option<Version>| match (&base, to) {
        (Some(from), Some(to)) => update_kind(from, to),
        _ => UpdateKind::None,
    };
    let newest = |same_minor: bool| {
        let from = base.as_ref()?;
        let newer = versions.available().filter(|v| v.pre.is_empty() && *v > from && compatible(parts(from), parts(v)));
        newer.filter(|v| !same_minor || v.minor == from.minor).max().map(Version::to_string)
    };
    PackageStatus {
        name: package.name.clone(),
        section: package.section,
        update: kind(&latest),
        wanted_update: kind(&wanted),
        latest: latest.map(|v| v.to_string()),
        wanted: wanted.map(|v| v.to_string()),
        newest_patch: newest(true),
        newest_minor: newest(false),
        deprecated: package
            .installed
            .as_deref()
            .filter(|v| versions.yanked(v))
            .map(|_| "yanked from crates.io".to_owned()),
        ..PackageStatus::default()
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Found {
    crates: Vec<FoundCrate>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FoundCrate {
    name: String,
    max_stable_version: Option<String>,
    newest_version: Option<String>,
    description: Option<String>,
    recent_downloads: Option<u64>,
}

/// crates.io's search, an exact name first.
pub async fn search(net: &Net, query: &str, refresh: bool) -> Result<Vec<SearchHit>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!("{API}?q={}&per_page=25", query_text(query));
    let found: Found = net.get(&url, "application/json", None, refresh).await?.json(&url)?;
    Ok(found
        .crates
        .into_iter()
        .map(|c| SearchHit {
            name: c.name,
            version: c.max_stable_version.or(c.newest_version),
            description: c.description.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty()),
            downloads: c.recent_downloads,
        })
        .collect())
}

pub async fn updates(net: &Net, packages: &[Package], refresh: bool) -> Result<UpdateReport> {
    let lookups: Vec<_> = packages.iter().map(|p| status(net, p, refresh)).collect();
    let statuses: Vec<PackageStatus> = stream::iter(lookups).buffered(PARALLEL).collect().await;
    let stale = statuses.iter().any(|s| s.stale);
    Ok(UpdateReport { packages: statuses, stale })
}

async fn status(net: &Net, package: &Package, refresh: bool) -> PackageStatus {
    let Source::Registry { name, range } = &package.source else {
        return PackageStatus { name: package.name.clone(), section: package.section, ..PackageStatus::default() };
    };
    match versions(net, name, refresh).await {
        Ok((versions, stale)) => PackageStatus { stale, ..status_of(package, range, &versions) },
        Err(e) => PackageStatus {
            name: package.name.clone(),
            section: package.section,
            error: Some(e.message),
            ..PackageStatus::default()
        },
    }
}

#[derive(Deserialize)]
struct CrateDoc {
    #[serde(rename = "crate")]
    krate: CrateInfo,
    #[serde(default)]
    versions: Vec<CrateVersion>,
}

#[derive(Deserialize)]
struct CrateInfo {
    name: String,
    description: Option<String>,
    homepage: Option<String>,
    repository: Option<String>,
    documentation: Option<String>,
    max_stable_version: Option<String>,
    max_version: Option<String>,
}

#[derive(Deserialize)]
struct CrateVersion {
    num: String,
    created_at: Option<String>,
    #[serde(default)]
    yanked: bool,
    license: Option<String>,
}

async fn crate_doc(net: &Net, name: &str, refresh: bool) -> Result<(CrateDoc, bool)> {
    let url = format!("{API}/{name}");
    let fetched = net.get(&url, "application/json", None, refresh).await?;
    Ok((fetched.json(&url)?, fetched.stale))
}

pub async fn details(net: &Net, name: &str, refresh: bool) -> Result<PackageDetails> {
    let (doc, stale) = crate_doc(net, name, refresh).await?;
    let mut versions: Vec<(Option<Version>, CrateVersion)> =
        doc.versions.into_iter().map(|v| (Version::parse(&v.num).ok(), v)).collect();
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    let latest = doc.krate.max_stable_version.or(doc.krate.max_version);
    let license = versions.iter().find(|(_, v)| Some(&v.num) == latest.as_ref()).and_then(|(_, v)| v.license.clone());
    Ok(PackageDetails {
        page: Some(format!("https://crates.io/crates/{}", doc.krate.name)),
        name: doc.krate.name,
        description: doc.krate.description.map(|d| d.trim().to_owned()),
        license,
        homepage: doc.krate.homepage.or(doc.krate.documentation),
        repository: doc.krate.repository.as_deref().and_then(notes::repository_page).or(doc.krate.repository),
        latest,
        versions: versions
            .into_iter()
            .map(|(_, v)| VersionInfo {
                version: v.num,
                published: v.created_at,
                deprecated: v.yanked.then(|| "yanked".to_owned()),
            })
            .collect(),
        stale,
    })
}

pub async fn release_notes(net: &Net, name: &str, from: Option<&str>, to: &str, refresh: bool) -> Result<ReleaseNotes> {
    let Some(between) = notes::Between::new(from, to) else {
        return Ok(ReleaseNotes { message: Some(format!("{to} is not a version")), ..ReleaseNotes::default() });
    };
    let (doc, _) = crate_doc(net, name, false).await?;
    let repository = doc.krate.repository;
    let mut places = Vec::new();
    // First the changelog the crate ships: unpacked by Cargo already, or from the published archive.
    let page = Some(format!("https://docs.rs/crate/{name}/{to}/source/"));
    match downloaded_changelog(name, to) {
        Some(text) => places.push(notes::Place::Text { text, page }),
        None => {
            if let Some(text) = archived_changelog(net, name, to, refresh).await {
                places.push(notes::Place::Text { text, page });
            }
        }
    }
    if let Some((owner, repo)) = repository.as_deref().and_then(notes::github_repo) {
        places.push(notes::Place::GithubReleases { owner: owner.clone(), repo: repo.clone() });
        // In a workspace the crate's folder is mostly named after it.
        let mut changelogs = notes::github_changelogs(&owner, &repo, Some(&format!("crates/{name}")));
        changelogs.insert(1, notes::github_changelogs(&owner, &repo, Some(name)).remove(0));
        places.extend(changelogs);
    }
    Ok(notes::first_found(net, name, &between, places, repository, refresh).await)
}

/// The names a changelog goes by, lower case.
const CHANGELOGS: [&str; 5] = ["changelog.md", "changes.md", "history.md", "releases.md", "release-notes.md"];

fn is_changelog(file: &str) -> bool {
    CHANGELOGS.contains(&file.to_lowercase().as_str())
}

/// The changelog of a crate Cargo has already downloaded and unpacked.
fn downloaded_changelog(name: &str, version: &str) -> Option<String> {
    let home =
        std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".cargo")))?;
    for registry in std::fs::read_dir(home.join("registry/src")).ok()?.flatten() {
        let Ok(files) = std::fs::read_dir(registry.path().join(format!("{name}-{version}"))) else { continue };
        for file in files.flatten() {
            if is_changelog(&file.file_name().to_string_lossy()) {
                return std::fs::read_to_string(file.path()).ok();
            }
        }
    }
    None
}

/// The changelog in the published `.crate` archive of `name` at `version`.
async fn archived_changelog(net: &Net, name: &str, version: &str, refresh: bool) -> Option<String> {
    let url = format!("https://static.crates.io/crates/{name}/{name}-{version}.crate");
    let archive = net.get(&url, "application/gzip", None, refresh).await.ok()?;
    changelog_in(&archive.body, &format!("{name}-{version}"))
}

/// The changelog at the top of the crate's folder `top` in a gzipped tar archive.
fn changelog_in(archive: &[u8], top: &str) -> Option<String> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for entry in tar.entries().ok()?.flatten() {
        let mut entry = entry;
        let path = entry.path().ok()?.into_owned();
        let mut parts = path.iter();
        let (Some(first), Some(file), None) = (parts.next(), parts.next(), parts.next()) else { continue };
        if first == top && is_changelog(&file.to_string_lossy()) {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut entry, &mut text).ok()?;
            return Some(text);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use pkgfussel_core::Section;

    #[test]
    fn changelogs_in_archives() {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (path, text) in [("demo-1.0.0/src/CHANGELOG.md", "nested"), ("demo-1.0.0/CHANGES.md", "## 1.0.0\n- first")]
        {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, path, text.as_bytes()).unwrap();
        }
        let archive = builder.into_inner().unwrap().finish().unwrap();
        assert_eq!(changelog_in(&archive, "demo-1.0.0").as_deref(), Some("## 1.0.0\n- first"));
        assert_eq!(changelog_in(&archive, "other-1.0.0"), None);
    }

    #[test]
    fn index_paths() {
        assert_eq!(index_url("a"), "https://index.crates.io/1/a");
        assert_eq!(index_url("io"), "https://index.crates.io/2/io");
        assert_eq!(index_url("syn"), "https://index.crates.io/3/s/syn");
        assert_eq!(index_url("Serde_JSON"), "https://index.crates.io/se/rd/serde_json");
    }

    #[test]
    fn statuses_follow_cargo_requirements() {
        let text = ["0.8.4", "0.8.5", "0.9.0", "0.9.1", "0.10.0-rc.1"]
            .iter()
            .map(|v| format!(r#"{{"name":"rand","vers":"{v}","yanked":{}}}"#, *v == "0.9.1"))
            .collect::<Vec<_>>()
            .join("\n");
        let versions = Versions::parse(&text);
        let package = Package {
            name: "rand".into(),
            section: Section::Dependencies,
            declared: "0.8".into(),
            source: Source::Registry { name: "rand".into(), range: "0.8".into() },
            installed: Some("0.8.4".into()),
            description: None,
            platforms: Vec::new(),
        };
        let s = status_of(&package, "0.8", &versions);
        // `0.8` is `^0.8`: 0.9 is outside, and a yanked 0.9.1 is no latest.
        assert_eq!(s.wanted.as_deref(), Some("0.8.5"));
        assert_eq!(s.wanted_update, UpdateKind::Patch);
        assert_eq!(s.latest.as_deref(), Some("0.9.0"));
        // Before 1.0 the minor part breaks: 0.9 is a major update, and patch and minor stay in 0.8.
        assert_eq!(s.update, UpdateKind::Major);
        assert_eq!((s.newest_patch.as_deref(), s.newest_minor.as_deref()), (Some("0.8.5"), Some("0.8.5")));
        assert_eq!(s.deprecated, None);
        let yanked = Package { installed: Some("0.9.1".into()), ..package };
        assert!(status_of(&yanked, "0.9", &versions).deprecated.is_some());
    }
}
