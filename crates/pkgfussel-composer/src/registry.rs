//! Versions, details, release notes and the search, from the repositories of a project.

use crate::manifest::Manifest;
use crate::repos::Repos;
use crate::version::{Constraint, Stability, Version};
use futures_util::{StreamExt, stream};
use pkgfussel_core::{
    Net, Package, PackageDetails, PackageStatus, ReleaseNotes, Result, SearchHit, Source, UpdateKind, UpdateReport,
    VersionInfo, compatible, notes,
};
use serde_json::{Map, Value};

const SITE: &str = "https://packagist.org";
const PARALLEL: usize = 8;

/// One published version, with what the minified document left out filled in from the one before.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub parsed: Option<Version>,
    pub fields: Map<String, Value>,
}

impl Release {
    fn text(&self, key: &str) -> Option<String> {
        self.fields.get(key).and_then(Value::as_str).map(str::to_owned).filter(|t| !t.trim().is_empty())
    }

    /// `abandoned` is `true` or the package to use instead.
    fn abandoned(&self) -> Option<String> {
        match self.fields.get("abandoned")? {
            Value::Bool(true) => Some("abandoned".to_owned()),
            Value::String(other) if !other.is_empty() => Some(format!("abandoned, use {other} instead")),
            _ => None,
        }
    }
}

/// Composer 2's minified lists only name what changed from the version before; `__unset` drops a key.
pub fn expand(list: &[Value], minified: bool) -> Vec<Release> {
    let mut current: Map<String, Value> = Map::new();
    let mut out = Vec::new();
    for item in list {
        let Some(item) = item.as_object() else { continue };
        if !minified {
            current.clear();
        }
        for (key, value) in item {
            if value.as_str() == Some("__unset") {
                current.remove(key);
            } else {
                current.insert(key.clone(), value.clone());
            }
        }
        let Some(version) = current.get("version").and_then(Value::as_str) else { continue };
        out.push(Release { version: version.to_owned(), parsed: Version::parse(version), fields: current.clone() });
    }
    out
}

/// The newest release a project takes by default: a stable one, or a pre-release when there is none.
fn newest<'a>(releases: impl Iterator<Item = &'a Release> + Clone) -> Option<&'a Release> {
    let parsed = releases.filter(|r| r.parsed.is_some());
    let by_version = |a: &&Release, b: &&Release| a.parsed.cmp(&b.parsed);
    parsed
        .clone()
        .filter(|r| r.parsed.as_ref().is_some_and(Version::is_stable))
        .max_by(by_version)
        .or_else(|| parsed.max_by(by_version))
}

fn update_kind(from: &Version, to: &Version) -> UpdateKind {
    if to <= from { UpdateKind::None } else { UpdateKind::between(from.three(), to.three()) }
}

/// Which pre-releases a project takes: `minimum-stability` and `prefer-stable` of composer.json.
#[derive(Clone, Copy, Debug)]
pub struct Stabilities {
    pub minimum: Stability,
    pub prefer_stable: bool,
}

impl Default for Stabilities {
    fn default() -> Self {
        Self { minimum: Stability::Stable, prefer_stable: false }
    }
}

impl Stabilities {
    pub fn of(manifest: &Manifest) -> Self {
        Self {
            minimum: manifest.minimum_stability.as_deref().and_then(Stability::parse).unwrap_or(Stability::Stable),
            prefer_stable: manifest.prefer_stable,
        }
    }
}

/// Like Composer: the highest version, but with prefer-stable a stable one when there is one.
fn pick(candidates: Vec<&Release>, prefer_stable: bool) -> Option<&Release> {
    let stable = candidates.iter().copied().filter(|r| r.parsed.as_ref().is_some_and(Version::is_stable));
    let preferred = if prefer_stable { stable.max_by_key(|r| r.parsed.clone()) } else { None };
    preferred.or_else(|| candidates.into_iter().max_by_key(|r| r.parsed.clone()))
}

pub fn status_of<'a>(
    package: &Package,
    constraint: &str,
    releases: &'a [Release],
    stabilities: Stabilities,
) -> PackageStatus {
    let flag = Stability::of_constraint(constraint);
    let constraint = Constraint::parse(constraint);
    let installed = package.installed.as_deref().and_then(Version::parse);
    // What the project allows, what the constraint asks for, and what is installed already.
    let lowest = [Some(stabilities.minimum), flag, installed.as_ref().map(|i| i.stability)].into_iter().flatten().min();
    let lowest = lowest.unwrap_or(Stability::Stable);
    let usable = |r: &&Release| r.parsed.as_ref().is_some_and(|v| v.stability >= lowest);
    let pick = |candidates: Vec<&'a Release>| pick(candidates, stabilities.prefer_stable);
    let allowed = |r: &&Release| constraint.as_ref().is_some_and(|c| r.parsed.as_ref().is_some_and(|v| c.matches(v)));
    let latest = pick(releases.iter().filter(usable).collect());
    let wanted = pick(releases.iter().filter(usable).filter(allowed).collect());
    let base = installed.clone().or_else(|| {
        releases
            .iter()
            .filter(usable)
            .filter(allowed)
            .min_by(|a, b| a.parsed.cmp(&b.parsed))
            .and_then(|r| r.parsed.clone())
    });
    let kind = |to: Option<&Release>| match (&base, to.and_then(|r| r.parsed.as_ref())) {
        (Some(from), Some(to)) => update_kind(from, to),
        _ => UpdateKind::None,
    };
    let newest_within = |same_minor: bool| {
        let from = base.as_ref()?;
        let candidates = releases
            .iter()
            .filter(usable)
            .filter(|r| {
                r.parsed.as_ref().is_some_and(|v| {
                    v > from && compatible(from.three(), v.three()) && (!same_minor || v.parts[..2] == from.parts[..2])
                })
            })
            .collect();
        pick(candidates).map(|r| r.version.clone())
    };
    let deprecated = package
        .installed
        .as_deref()
        .and_then(|v| releases.iter().find(|r| r.version == v))
        .or(latest)
        .and_then(Release::abandoned);
    PackageStatus {
        name: package.name.clone(),
        section: package.section,
        update: kind(latest),
        wanted_update: kind(wanted),
        latest: latest.map(|r| r.version.clone()),
        wanted: wanted.map(|r| r.version.clone()),
        newest_patch: newest_within(true),
        newest_minor: newest_within(false),
        deprecated,
        ..PackageStatus::default()
    }
}

pub async fn updates(
    net: &Net,
    repos: &Repos,
    stabilities: Stabilities,
    packages: &[Package],
    refresh: bool,
) -> Result<UpdateReport> {
    let lookups: Vec<_> = packages.iter().map(|p| status(net, repos, stabilities, p, refresh)).collect();
    let statuses: Vec<PackageStatus> = stream::iter(lookups).buffered(PARALLEL).collect().await;
    let stale = statuses.iter().any(|s| s.stale);
    Ok(UpdateReport { packages: statuses, stale })
}

async fn status(net: &Net, repos: &Repos, stabilities: Stabilities, package: &Package, refresh: bool) -> PackageStatus {
    let Source::Registry { name, range } = &package.source else {
        return PackageStatus { name: package.name.clone(), section: package.section, ..PackageStatus::default() };
    };
    match repos.releases(net, name, refresh).await {
        Ok(found) => PackageStatus { stale: found.stale, ..status_of(package, range, &found.releases, stabilities) },
        Err(e) => PackageStatus {
            name: package.name.clone(),
            section: package.section,
            error: Some(e.message),
            ..PackageStatus::default()
        },
    }
}

pub async fn details(net: &Net, repos: &Repos, name: &str, refresh: bool) -> Result<PackageDetails> {
    let found = repos.releases(net, name, refresh).await?;
    let (releases, stale) = (found.releases, found.stale);
    let public = repos.list[found.repo].is_packagist();
    let latest = newest(releases.iter());
    let newest_first = releases.first();
    let about = latest.or(newest_first);
    let licenses = about
        .and_then(|r| r.fields.get("license"))
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" OR "));
    let repository = about.and_then(repository_url);
    let mut sorted: Vec<&Release> = releases.iter().collect();
    sorted.sort_by(|a, b| b.parsed.cmp(&a.parsed));
    Ok(PackageDetails {
        name: name.to_owned(),
        description: about.and_then(|r| r.text("description")),
        license: licenses.filter(|l| !l.is_empty()),
        homepage: about.and_then(|r| r.text("homepage")),
        repository: repository.as_deref().and_then(notes::repository_page),
        page: public.then(|| format!("{SITE}/packages/{name}")),
        latest: latest.map(|r| r.version.clone()),
        versions: sorted
            .into_iter()
            .map(|r| VersionInfo { version: r.version.clone(), published: r.text("time"), deprecated: r.abandoned() })
            .collect(),
        stale,
    })
}

fn repository_url(release: &Release) -> Option<String> {
    release.fields.get("source")?.get("url")?.as_str().map(str::to_owned)
}

pub async fn release_notes(
    net: &Net,
    repos: &Repos,
    name: &str,
    from: Option<&str>,
    to: &str,
    refresh: bool,
) -> Result<ReleaseNotes> {
    // The notes compare semver versions: without the `v` most tags have.
    let plain = |v: &str| v.trim().trim_start_matches(['v', 'V']).to_owned();
    let (from, to) = (from.map(plain), plain(to));
    let Some(between) = notes::Between::new(from.as_deref(), &to) else {
        return Ok(ReleaseNotes { message: Some(format!("{to} is not a version")), ..ReleaseNotes::default() });
    };
    let releases = repos.releases(net, name, false).await?.releases;
    let repository = newest(releases.iter()).or(releases.first()).and_then(repository_url);
    let mut places = Vec::new();
    if let Some((owner, repo)) = repository.as_deref().and_then(notes::github_repo) {
        places.push(notes::Place::GithubReleases { owner: owner.clone(), repo: repo.clone() });
        places.extend(notes::github_changelogs(&owner, &repo, None));
    }
    Ok(notes::first_found(net, name, &between, places, repository, refresh).await)
}

pub async fn search(net: &Net, repos: &Repos, query: &str, refresh: bool) -> Result<Vec<SearchHit>> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    Ok(repos.search(net, query, refresh).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pkgfussel_core::Section;

    fn releases() -> Vec<Release> {
        let list: Vec<Value> = serde_json::from_str(
            r#"[
              {"version":"3.0.0-beta1","description":"Logs","license":["MIT"],"source":{"url":"https://github.com/a/b.git"}},
              {"version":"2.1.0"},
              {"version":"2.0.1","abandoned":"other/log"},
              {"version":"1.9.0","abandoned":"__unset"},
              {"version":"1.8.2"},
              {"version":"0.3.4"}
            ]"#,
        )
        .unwrap();
        expand(&list, true)
    }

    #[test]
    fn minified_documents() {
        let all = releases();
        assert_eq!(all.len(), 6);
        assert_eq!(all[1].text("description").as_deref(), Some("Logs"));
        assert_eq!(all[2].abandoned().as_deref(), Some("abandoned, use other/log instead"));
        assert_eq!(all[3].abandoned(), None);
        assert_eq!(newest(all.iter()).map(|r| r.version.as_str()), Some("2.1.0"));
    }

    #[test]
    fn status_with_composer_constraints() {
        let package = |installed: &str, constraint: &str| Package {
            name: "a/b".into(),
            section: Section::Dependencies,
            declared: constraint.into(),
            source: Source::Registry { name: "a/b".into(), range: constraint.into() },
            installed: Some(installed.into()),
            description: None,
            platforms: Vec::new(),
        };
        let all = releases();
        // `~1.8` goes up to below 2.0.
        let s = status_of(&package("1.8.2", "~1.8"), "~1.8", &all, Stabilities::default());
        assert_eq!((s.wanted.as_deref(), s.latest.as_deref()), (Some("1.9.0"), Some("2.1.0")));
        assert_eq!((s.wanted_update, s.update), (UpdateKind::Minor, UpdateKind::Major));
        assert_eq!((s.newest_patch, s.newest_minor.as_deref()), (None, Some("1.9.0")));
        assert_eq!(s.deprecated, None);
        let s = status_of(&package("2.0.1", "^2.0"), "^2.0", &all, Stabilities::default());
        assert_eq!(s.deprecated.as_deref(), Some("abandoned, use other/log instead"));
        // 0.x: the minor part breaks.
        let s = status_of(&package("0.3.4", "^0.3"), "^0.3", &all, Stabilities::default());
        assert_eq!((s.wanted.as_deref(), s.update), (Some("0.3.4"), UpdateKind::Major));
    }

    #[test]
    fn stabilities_and_flags() {
        let all = releases();
        let package = |constraint: &str| Package {
            name: "a/b".into(),
            section: Section::Dependencies,
            declared: constraint.into(),
            source: Source::Registry { name: "a/b".into(), range: constraint.into() },
            installed: Some("2.1.0".into()),
            description: None,
            platforms: Vec::new(),
        };
        let check = |constraint: &str, minimum, prefer_stable| {
            let s = status_of(&package(constraint), constraint, &all, Stabilities { minimum, prefer_stable });
            (s.wanted, s.latest)
        };
        let both = |v: &str| (Some(v.to_owned()), Some(v.to_owned()));
        assert_eq!(check("^2.0 || ^3.0", Stability::Stable, false), both("2.1.0"));
        assert_eq!(check("^2.0 || ^3.0", Stability::Beta, false), both("3.0.0-beta1"));
        // prefer-stable takes the stable one while there is one.
        assert_eq!(check("^2.0 || ^3.0", Stability::Beta, true), both("2.1.0"));
        assert_eq!(check("^3.0@beta", Stability::Stable, false), both("3.0.0-beta1"));
        assert_eq!(check("^3.0", Stability::Rc, false), (None, Some("2.1.0".to_owned())));
    }
}
