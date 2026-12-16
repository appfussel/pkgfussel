use crate::npmrc::Registries;
use futures_util::{StreamExt, stream};
use nodejs_semver::{Range, Version};
use pkgfussel_core::{
    Net, Package, PackageDetails, PackageStatus, ReleaseNotes, Result, SearchHit, Source, UpdateKind, UpdateReport,
    VersionInfo, compatible, notes, query_text,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// Registry requests running at once.
const PARALLEL: usize = 16;
/// The small document npm clients install from: versions and tags, no readme.
const ABBREVIATED: &str = "application/vnd.npm.install-v1+json; q=1.0, application/json; q=0.8";

/// A registry document ("packument"); the abbreviated one has only some of the fields.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Packument {
    name: String,
    description: Option<String>,
    license: Option<Value>,
    homepage: Option<String>,
    repository: Option<Value>,
    #[serde(rename = "dist-tags")]
    dist_tags: HashMap<String, String>,
    versions: HashMap<String, VersionManifest>,
    time: HashMap<String, Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct VersionManifest {
    deprecated: Option<Value>,
    dist: Dist,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Dist {
    unpacked_size: Option<u64>,
}

impl Packument {
    fn deprecated(&self, version: &str) -> Option<String> {
        match self.versions.get(version)?.deprecated.as_ref()? {
            Value::String(message) if !message.trim().is_empty() => Some(message.clone()),
            Value::Bool(true) => Some("deprecated".to_owned()),
            _ => None,
        }
    }

    fn latest(&self) -> Option<Version> {
        if let Some(tag) = self.dist_tags.get("latest").and_then(|v| Version::parse(v).ok()) {
            return Some(tag);
        }
        self.parsed().into_iter().filter(|v| !v.is_prerelease()).max()
    }

    fn parsed(&self) -> Vec<Version> {
        self.versions.keys().filter_map(|v| Version::parse(v).ok()).collect()
    }

    /// The package's folder in a monorepo, as `repository.directory` names it.
    fn repository_directory(&self) -> Option<String> {
        self.repository.as_ref()?.get("directory")?.as_str().map(str::to_owned)
    }

    fn repository_url(&self) -> Option<String> {
        match self.repository.as_ref()? {
            Value::String(url) => Some(url.clone()),
            Value::Object(o) => o.get("url")?.as_str().map(str::to_owned),
            _ => None,
        }
    }
}

/// The published versions of `name` that are not deprecated, from the registry it comes from.
pub(crate) async fn published(net: &Net, registries: &Registries, name: &str) -> Option<Vec<Version>> {
    let (doc, _) = packument(net, registries, name, ABBREVIATED, false).await.ok()?;
    let versions = doc.versions.keys().filter(|v| doc.deprecated(v).is_none());
    Some(versions.filter_map(|v| Version::parse(v).ok()).collect())
}

async fn packument(
    net: &Net,
    registries: &Registries,
    name: &str,
    accept: &str,
    refresh: bool,
) -> Result<(Packument, bool)> {
    let url = registries.url(name);
    let auth = registries.auth_for(name);
    let fetched = net.get(&url, accept, auth.as_deref(), refresh).await?;
    Ok((fetched.json(&url)?, fetched.stale))
}

fn parts(v: &Version) -> [u64; 3] {
    [v.major(), v.minor(), v.patch()]
}

/// How far `to` is from `from`.
pub fn update_kind(from: &Version, to: &Version) -> UpdateKind {
    if to <= from { UpdateKind::None } else { UpdateKind::between(parts(from), parts(to)) }
}

/// Latest, wanted and the update kinds of a dependency, from its registry document.
fn status_of(package: &Package, range: Option<&str>, doc: &Packument) -> PackageStatus {
    let latest = doc.latest();
    let range = range.and_then(|r| Range::parse(if r.trim().is_empty() { "*" } else { r }).ok());
    let wanted = range.as_ref().and_then(|range| match &latest {
        Some(latest) if latest.satisfies(range) => Some(latest.clone()),
        _ => range.max_satisfying(&doc.parsed()).cloned(),
    });
    let installed = package.installed.as_deref().and_then(|v| Version::parse(v).ok());
    // Without an install, compare with the lowest version the manifest allows.
    let base = installed.clone().or_else(|| range.as_ref().and_then(Range::min_version));
    let kind = |to: &Option<Version>| match (&base, to) {
        (Some(from), Some(to)) => update_kind(from, to),
        _ => UpdateKind::None,
    };
    // Releases only: a pre-release is never picked for "update all".
    let newest = |same_minor: bool| {
        let from = base.as_ref()?;
        let newer =
            doc.parsed().into_iter().filter(|v| !v.is_prerelease() && v > from && compatible(parts(from), parts(v)));
        newer.filter(|v| !same_minor || v.minor() == from.minor()).max().map(|v| v.to_string())
    };
    let checked = installed.as_ref().or(wanted.as_ref()).map(Version::to_string);
    PackageStatus {
        name: package.name.clone(),
        section: package.section,
        update: kind(&latest),
        wanted_update: kind(&wanted),
        latest: latest.map(|v| v.to_string()),
        wanted: wanted.map(|v| v.to_string()),
        newest_patch: newest(true),
        newest_minor: newest(false),
        deprecated: checked.and_then(|v| doc.deprecated(&v)),
        ..PackageStatus::default()
    }
}

pub async fn updates(net: &Net, root: &Path, packages: &[Package], refresh: bool) -> Result<UpdateReport> {
    let registries = Registries::load(root).await;
    // Built up front: a closure inside the stream trips the compiler's lifetime inference for `Send`.
    let lookups: Vec<_> = packages.iter().map(|package| status(net, &registries, package, refresh)).collect();
    let statuses: Vec<PackageStatus> = stream::iter(lookups).buffered(PARALLEL).collect().await;
    let stale = statuses.iter().any(|s| s.stale);
    Ok(UpdateReport { packages: statuses, stale })
}

async fn status(net: &Net, registries: &Registries, package: &Package, refresh: bool) -> PackageStatus {
    let (name, range) = match &package.source {
        Source::Registry { name, range } => (name.as_str(), Some(range.as_str())),
        // The range lives in pnpm-workspace.yaml; latest and the update kind still work.
        Source::Catalog { .. } => (package.name.as_str(), None),
        // An override's value is the range, when it is one.
        Source::Override { .. } => (
            package.name.as_str(),
            nodejs_semver::Range::parse(&package.declared).is_ok().then_some(package.declared.as_str()),
        ),
        _ => return PackageStatus { name: package.name.clone(), section: package.section, ..PackageStatus::default() },
    };
    match packument(net, registries, name, ABBREVIATED, refresh).await {
        Ok((doc, stale)) => PackageStatus { stale, ..status_of(package, range, &doc) },
        Err(e) => PackageStatus {
            name: package.name.clone(),
            section: package.section,
            error: Some(e.message),
            ..PackageStatus::default()
        },
    }
}

pub async fn registry_sizes(net: &Net, root: &Path, packages: &[(String, String)]) -> Vec<Option<u64>> {
    let registries = Registries::load(root).await;
    let lookups: Vec<_> =
        packages.iter().map(|(name, version)| unpacked_size(net, &registries, name, version)).collect();
    stream::iter(lookups).buffered(PARALLEL).collect().await
}

/// From the cached document of the update check, when there is one.
async fn unpacked_size(net: &Net, registries: &Registries, name: &str, version: &str) -> Option<u64> {
    let (doc, _) = packument(net, registries, name, ABBREVIATED, false).await.ok()?;
    doc.versions.get(version)?.dist.unpacked_size
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Found {
    objects: Vec<FoundObject>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FoundObject {
    package: FoundPackage,
    downloads: Option<FoundDownloads>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FoundPackage {
    name: String,
    version: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FoundDownloads {
    monthly: Option<u64>,
}

/// The registry's search; a scoped query searches the registry of its scope.
pub async fn search(net: &Net, root: &Path, query: &str, refresh: bool) -> Result<Vec<SearchHit>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let registries = Registries::load(root).await;
    let url = format!("{}/-/v1/search?text={}&size=25", registries.for_package(query), query_text(query));
    let fetched = net.get(&url, "application/json", registries.auth_for(query).as_deref(), refresh).await?;
    let found: Found = fetched.json(&url)?;
    Ok(found
        .objects
        .into_iter()
        .filter(|o| !o.package.name.is_empty())
        .map(|o| SearchHit {
            name: o.package.name,
            version: o.package.version,
            description: o.package.description.filter(|d| !d.trim().is_empty()),
            downloads: o.downloads.and_then(|d| d.monthly),
        })
        .collect())
}

pub async fn details(net: &Net, root: &Path, name: &str, refresh: bool) -> Result<PackageDetails> {
    let registries = Registries::load(root).await;
    let (doc, stale) = packument(net, &registries, name, "application/json", refresh).await?;
    let mut versions: Vec<(Option<Version>, VersionInfo)> = doc
        .versions
        .keys()
        .map(|v| {
            let info = VersionInfo {
                version: v.clone(),
                published: doc.time.get(v).and_then(Value::as_str).map(str::to_owned),
                deprecated: doc.deprecated(v),
            };
            (Version::parse(v).ok(), info)
        })
        .collect();
    // Newest first; whatever does not parse goes last.
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    let license = match &doc.license {
        Some(Value::String(l)) => Some(l.clone()),
        Some(Value::Object(o)) => o.get("type").and_then(Value::as_str).map(str::to_owned),
        _ => None,
    };
    Ok(PackageDetails {
        name: if doc.name.is_empty() { name.to_owned() } else { doc.name.clone() },
        description: doc.description.clone().filter(|d| !d.trim().is_empty()),
        license,
        homepage: doc.homepage.clone(),
        repository: doc.repository_url().as_deref().and_then(notes::repository_page),
        page: registries.is_public(name).then(|| format!("https://www.npmjs.com/package/{name}")),
        latest: doc.latest().map(|v| v.to_string()),
        versions: versions.into_iter().map(|(_, info)| info).collect(),
        stale,
    })
}

pub async fn release_notes(
    net: &Net,
    root: &Path,
    name: &str,
    from: Option<&str>,
    to: &str,
    refresh: bool,
) -> Result<ReleaseNotes> {
    let Some(between) = notes::Between::new(from, to) else {
        return Ok(ReleaseNotes { message: Some(format!("{to} is not a version")), ..ReleaseNotes::default() });
    };
    let registries = Registries::load(root).await;
    let (doc, _) = packument(net, &registries, name, "application/json", false).await?;
    let mut places = Vec::new();
    // First the changelog the package ships, which needs no GitHub; jsDelivr serves the files of
    // every public npm package, and only those are asked about there.
    if registries.is_public(name) {
        let url = format!("https://cdn.jsdelivr.net/npm/{name}@{to}/CHANGELOG.md");
        places.push(notes::Place::Changelog { page: url.clone(), url });
    }
    if let Some((owner, repo)) = doc.repository_url().as_deref().and_then(notes::github_repo) {
        places.push(notes::Place::GithubReleases { owner: owner.clone(), repo: repo.clone() });
        places.extend(notes::github_changelogs(&owner, &repo, doc.repository_directory().as_deref()));
    }
    Ok(notes::first_found(net, name, &between, places, doc.repository_url(), refresh).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pkgfussel_core::Section;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn kinds() {
        assert_eq!(update_kind(&v("1.2.3"), &v("1.2.3")), UpdateKind::None);
        assert_eq!(update_kind(&v("1.2.3"), &v("1.2.4")), UpdateKind::Patch);
        assert_eq!(update_kind(&v("1.2.3"), &v("1.3.0")), UpdateKind::Minor);
        assert_eq!(update_kind(&v("1.2.3"), &v("2.0.0")), UpdateKind::Major);
        assert_eq!(update_kind(&v("2.0.0-rc.1"), &v("2.0.0")), UpdateKind::Prerelease);
        // Before 1.0 the first part that is not 0 breaks.
        assert_eq!(update_kind(&v("0.4.22"), &v("0.4.23")), UpdateKind::Patch);
        assert_eq!(update_kind(&v("0.4.22"), &v("0.5.0")), UpdateKind::Major);
        assert_eq!(update_kind(&v("0.0.12"), &v("0.0.16")), UpdateKind::Major);
        assert_eq!(update_kind(&v("0.9.1"), &v("1.0.0")), UpdateKind::Major);
        // Ahead of latest, e.g. a `next` tag installed.
        assert_eq!(update_kind(&v("3.0.0-beta.1"), &v("2.9.0")), UpdateKind::None);
    }

    fn doc() -> Packument {
        let json = r#"{
            "name": "demo",
            "dist-tags": { "latest": "2.1.0", "next": "3.0.0-beta.1" },
            "versions": {
                "1.0.0": {}, "1.4.2": { "deprecated": "Security issue, use 1.4.3" }, "1.4.3": {},
                "2.0.0": {}, "2.1.0": {}, "3.0.0-beta.1": {}
            }
        }"#;
        serde_json::from_str(json).unwrap()
    }

    fn package(declared: &str, installed: Option<&str>) -> Package {
        Package {
            name: "demo".into(),
            section: Section::Dependencies,
            declared: declared.into(),
            source: Source::Registry { name: "demo".into(), range: declared.into() },
            installed: installed.map(Into::into),
            description: None,
            platforms: Vec::new(),
        }
    }

    #[test]
    fn status_inside_and_outside_the_range() {
        let s = status_of(&package("^1.4.0", Some("1.4.2")), Some("^1.4.0"), &doc());
        assert_eq!((s.latest.as_deref(), s.wanted.as_deref()), (Some("2.1.0"), Some("1.4.3")));
        assert_eq!((s.update, s.wanted_update), (UpdateKind::Major, UpdateKind::Patch));
        assert_eq!(s.deprecated.as_deref(), Some("Security issue, use 1.4.3"));
        assert_eq!((s.newest_patch.as_deref(), s.newest_minor.as_deref()), (Some("1.4.3"), Some("1.4.3")));

        let s = status_of(&package("^2.0.0", Some("2.1.0")), Some("^2.0.0"), &doc());
        assert_eq!((s.update, s.wanted.as_deref(), s.deprecated), (UpdateKind::None, Some("2.1.0"), None));
        assert_eq!((s.newest_patch, s.newest_minor), (None, None));

        let s = status_of(&package("^2.0.0", Some("2.0.0")), Some("^2.0.0"), &doc());
        assert_eq!((s.newest_patch, s.newest_minor.as_deref()), (None, Some("2.1.0")));
    }

    #[test]
    fn status_without_install_uses_the_range() {
        let s = status_of(&package("~2.0.0", None), Some("~2.0.0"), &doc());
        assert_eq!(
            (s.update, s.wanted.as_deref(), s.wanted_update),
            (UpdateKind::Minor, Some("2.0.0"), UpdateKind::None)
        );
        // A tag as range: the lowest version is unknown, so no kind.
        let s = status_of(&package("latest", None), Some("latest"), &doc());
        assert_eq!((s.latest.as_deref(), s.update), (Some("2.1.0"), UpdateKind::None));
    }
}
