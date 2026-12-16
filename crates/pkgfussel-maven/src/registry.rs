//! Versions, details and search from Maven Central and the repositories a pom names.

use crate::pom::{Model, Pom};
use crate::settings::{self, Login};
use crate::version::{Requirement, Version};
use futures_util::{StreamExt, stream};
use pkgfussel_core::{
    Error, ErrorKind, Net, Package, PackageDetails, PackageStatus, ReleaseNotes, Result, SearchHit, Source, UpdateKind,
    UpdateReport, VersionInfo, notes, query_text,
};
use roxmltree::Document;
use std::path::Path;

pub const CENTRAL: &str = "https://repo.maven.apache.org/maven2";
const PARALLEL: usize = 8;

/// The repositories asked, in Maven's order: those the poms name, then Central.
pub struct Repos(pub Vec<Repo>);

/// A repository to ask, behind its mirror when the settings name one.
#[derive(Clone, Debug, PartialEq)]
pub struct Repo {
    pub url: String,
    pub login: Login,
}

impl Repo {
    fn auth(&self) -> Option<&str> {
        match &self.login {
            Login::Header(value) => Some(value),
            _ => None,
        }
    }

    /// `e` with the reason the settings give no login, when they give none that works.
    fn explain(&self, e: Error) -> Error {
        match &self.login {
            Login::Unusable(why) if e.kind == ErrorKind::Unavailable => {
                Error::unavailable(format!("{}; {why}", e.message))
            }
            _ => e,
        }
    }
}

impl Repos {
    /// `urls` in this order, without logins.
    pub fn plain(urls: impl IntoIterator<Item = String>) -> Self {
        let mut list: Vec<Repo> = Vec::new();
        for url in urls {
            let url = url.trim_end_matches('/').to_owned();
            if !list.iter().any(|r| r.url == url) {
                list.push(Repo { url, login: Login::None });
            }
        }
        Self(list)
    }

    pub fn of(root: &Path) -> Self {
        let settings = settings::load(root);
        let mut declared: Vec<(String, String)> =
            Model::load(&root.join("pom.xml")).map(|m| m.repositories()).unwrap_or_default();
        declared.extend(settings.repositories.iter().cloned());
        declared.push(("central".to_owned(), CENTRAL.to_owned()));
        let mut list: Vec<Repo> = Vec::new();
        for (id, url) in declared {
            let (id, url) = settings.mirrored(&id, &url);
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                continue;
            }
            let mut url = url.trim_end_matches('/').to_owned();
            if url == "https://repo1.maven.org/maven2" {
                url = CENTRAL.to_owned();
            }
            if !list.iter().any(|r| r.url == url) {
                list.push(Repo { url, login: settings.login(&id) });
            }
        }
        Self(list)
    }

    /// The published versions of `group:artifact`, oldest first, from the first repository that has it.
    pub async fn versions(&self, net: &Net, name: &str, refresh: bool) -> Result<Found> {
        let (group, artifact) = split(name)?;
        let mut problem = None;
        for repo in &self.0 {
            let url = format!("{}/{}/{artifact}/maven-metadata.xml", repo.url, group.replace('.', "/"));
            match net.get(&url, "application/xml", repo.auth(), refresh).await {
                Ok(fetched) => {
                    let text = String::from_utf8_lossy(&fetched.body);
                    let doc = Document::parse(&text).map_err(|e| Error::invalid(format!("{url}: {e}")))?;
                    let mut versions: Vec<Version> = doc
                        .descendants()
                        .filter(|n| n.has_tag_name("version") && n.parent().is_some_and(|p| p.has_tag_name("versions")))
                        .filter_map(|n| Version::parse(n.text()?))
                        .collect();
                    versions.sort();
                    return Ok(Found { versions, stale: fetched.stale, repo: repo.clone() });
                }
                Err(e) if e.kind == ErrorKind::NotFound => {}
                Err(e) => problem = problem.or(Some(repo.explain(e))),
            }
        }
        Err(problem.unwrap_or_else(|| Error::not_found(format!("No repository of this project has {name}"))))
    }
}

pub struct Found {
    pub versions: Vec<Version>,
    pub stale: bool,
    pub repo: Repo,
}

fn split(name: &str) -> Result<(&str, &str)> {
    name.split_once(':').ok_or_else(|| Error::invalid(format!("{name} is not groupId:artifactId")))
}

/// The newest of `versions`: pre-releases only after one, so a milestone is no update for a release.
fn newest<'a>(versions: impl Iterator<Item = &'a Version>, pre: bool) -> Option<&'a Version> {
    versions.filter(|v| pre || !v.is_prerelease()).max()
}

pub fn status_of(package: &Package, versions: &[Version]) -> PackageStatus {
    let mut status = PackageStatus { name: package.name.clone(), section: package.section, ..PackageStatus::default() };
    let installed = package.installed.as_deref().and_then(Version::parse);
    let declared = Requirement::parse(&package.declared);
    let pre = installed.as_ref().is_some_and(Version::is_prerelease);
    // `33.0-jre` stays on the `jre` line, never `android`.
    let flavor = installed.as_ref().or(match &declared {
        Some(Requirement::Soft(v)) => Some(v),
        _ => None,
    });
    let flavor = flavor.and_then(Version::flavor).map(str::to_owned);
    let same: Vec<Version> = versions.iter().filter(|v| v.flavor().map(str::to_owned) == flavor).cloned().collect();
    let versions = if same.is_empty() { versions } else { &same[..] };
    let latest = newest(versions.iter(), pre);
    status.latest = latest.map(|v| v.text.clone());
    let wanted = match &declared {
        Some(Requirement::Soft(v)) => versions.iter().find(|x| *x == v).or(Some(v)),
        Some(r) => newest(versions.iter().filter(|v| r.matches(v)), pre),
        None => None,
    };
    status.wanted = wanted.map(|v| v.text.clone());
    let Some(from) = installed.as_ref().or(wanted) else { return status };
    let kind = |to: Option<&Version>| match to {
        Some(to) if to > from => UpdateKind::between(from.parts(), to.parts()),
        _ => UpdateKind::None,
    };
    status.update = kind(latest);
    status.wanted_update = kind(wanted);
    let newer = || versions.iter().filter(|v| *v > from && (pre || !v.is_prerelease()));
    let [major, minor, _] = from.parts();
    status.newest_patch = newer().filter(|v| v.parts()[..2] == [major, minor]).max().map(|v| v.text.clone());
    status.newest_minor = newer().filter(|v| v.parts()[0] == major).max().map(|v| v.text.clone());
    status
}

pub async fn updates(net: &Net, repos: &Repos, packages: &[Package], refresh: bool) -> Result<UpdateReport> {
    let lookups: Vec<_> = packages.iter().map(|p| status(net, repos, p, refresh)).collect();
    let statuses: Vec<PackageStatus> = stream::iter(lookups).buffered(PARALLEL).collect().await;
    let stale = statuses.iter().any(|s| s.stale);
    Ok(UpdateReport { packages: statuses, stale })
}

async fn status(net: &Net, repos: &Repos, package: &Package, refresh: bool) -> PackageStatus {
    if !matches!(package.source, Source::Registry { .. } | Source::Catalog { .. }) || !package.name.contains(':') {
        return PackageStatus { name: package.name.clone(), section: package.section, ..PackageStatus::default() };
    }
    match repos.versions(net, &package.name, refresh).await {
        Ok(found) => PackageStatus { stale: found.stale, ..status_of(package, &found.versions) },
        Err(e) => PackageStatus {
            name: package.name.clone(),
            section: package.section,
            error: Some(e.message),
            ..PackageStatus::default()
        },
    }
}

/// The pom of one published version, as text.
async fn published_pom(net: &Net, repo: &Repo, name: &str, version: &str) -> Option<(Pom, String)> {
    let (group, artifact) = split(name).ok()?;
    let url = format!("{}/{}/{artifact}/{version}/{artifact}-{version}.pom", repo.url, group.replace('.', "/"));
    let fetched = net.get(&url, "application/xml", repo.auth(), false).await.ok()?;
    let text = String::from_utf8_lossy(&fetched.body).into_owned();
    Some((Pom::parse(&text, url.into()).ok()?, text))
}

/// License, project page and source repository of a published pom.
fn license_and_scm(text: &str) -> (Option<String>, Option<String>, Option<String>) {
    let Ok(doc) = Document::parse(text) else { return (None, None, None) };
    let find = |path: &[&str]| -> Option<String> {
        let mut node = doc.root_element();
        for part in path {
            node = node.children().find(|c| c.has_tag_name(*part))?;
        }
        node.text().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
    };
    (find(&["licenses", "license", "name"]), find(&["url"]), find(&["scm", "url"]))
}

pub async fn details(net: &Net, repos: &Repos, name: &str, refresh: bool) -> Result<PackageDetails> {
    let found = repos.versions(net, name, refresh).await?;
    let latest = newest(found.versions.iter(), false).or(found.versions.last());
    let (group, artifact) = split(name)?;
    let mut details = PackageDetails {
        name: name.to_owned(),
        latest: latest.map(|v| v.text.clone()),
        versions: found
            .versions
            .iter()
            .rev()
            .map(|v| VersionInfo { version: v.text.clone(), published: None, deprecated: None })
            .collect(),
        stale: found.stale,
        page: (found.repo.url == CENTRAL).then(|| format!("https://central.sonatype.com/artifact/{group}/{artifact}")),
        description: None,
        license: None,
        homepage: None,
        repository: None,
    };
    // What the pom leaves out comes from its parents, like guava's licence from guava-parent.
    let mut next = latest.map(|v| (name.to_owned(), v.text.clone()));
    for _ in 0..4 {
        let Some((at, version)) = next.take() else { break };
        let Some((pom, text)) = published_pom(net, &found.repo, &at, &version).await else { break };
        let (license, homepage, scm) = license_and_scm(&text);
        details.description = details.description.take().or(pom.description).or(pom.name);
        details.license = details.license.take().or(license);
        details.homepage = details.homepage.take().or(homepage);
        details.repository = details.repository.take().or(scm);
        if details.license.is_some() && details.repository.is_some() {
            break;
        }
        next = pom.parent.map(|p| (format!("{}:{}", p.group, p.artifact), p.version));
    }
    Ok(details)
}

pub async fn release_notes(
    net: &Net,
    repos: &Repos,
    name: &str,
    from: Option<&str>,
    to: &str,
    refresh: bool,
) -> Result<ReleaseNotes> {
    let Some(between) = notes::Between::new(from, to) else {
        return Ok(ReleaseNotes {
            message: Some(format!("{to} is not a version notes can be found for")),
            ..ReleaseNotes::default()
        });
    };
    let repository = details(net, repos, name, false).await.ok().and_then(|d| d.repository.or(d.homepage));
    let mut places = Vec::new();
    if let Some((owner, repo)) = repository.as_deref().and_then(notes::github_repo) {
        places.push(notes::Place::GithubReleases { owner: owner.clone(), repo: repo.clone() });
        places.extend(notes::github_changelogs(&owner, &repo, None));
    }
    Ok(notes::first_found(net, name, &between, places, repository, refresh).await)
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct SearchAnswer {
    response: SearchResponse,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct SearchResponse {
    docs: Vec<SearchDoc>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct SearchDoc {
    g: String,
    a: String,
    latest_version: Option<String>,
}

/// Central's search; `group:artifact` looks for exactly that.
pub async fn search(net: &Net, query: &str, refresh: bool) -> Result<Vec<SearchHit>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let q = match query.split_once(':') {
        Some((g, a)) if !g.is_empty() && !a.is_empty() => format!("g:\"{g}\" AND a:\"{a}\""),
        _ => query.to_owned(),
    };
    let url = format!("https://search.maven.org/solrsearch/select?q={}&rows=20&wt=json", query_text(&q));
    let fetched = net.get(&url, "application/json", None, refresh).await?;
    let answer: SearchAnswer = fetched.json(&url)?;
    Ok(answer
        .response
        .docs
        .into_iter()
        .map(|d| SearchHit {
            name: format!("{}:{}", d.g, d.a),
            version: d.latest_version,
            description: None,
            downloads: None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repositories_with_settings_of_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join(".mvn")).unwrap();
        std::fs::write(
            root.join("pom.xml"),
            "<project><artifactId>demo</artifactId><repositories>\
             <repository><id>company</id><url>https://maven.company.example/releases/</url></repository>\
             </repositories></project>",
        )
        .unwrap();
        std::fs::write(root.join(".mvn/maven.config"), "--batch-mode\n--settings=.mvn/settings.xml\n").unwrap();
        std::fs::write(
            root.join(".mvn/settings.xml"),
            "<settings><servers><server><id>company</id><username>ci</username><password>pw</password></server></servers>\
             <mirrors><mirror><id>proxy</id><url>https://proxy.example/maven</url><mirrorOf>central</mirrorOf></mirror></mirrors></settings>",
        )
        .unwrap();
        let repos = Repos::of(root);
        let urls: Vec<&str> = repos.0.iter().map(|r| r.url.as_str()).collect();
        assert_eq!(urls, ["https://maven.company.example/releases", "https://proxy.example/maven"]);
        assert!(matches!(&repos.0[0].login, Login::Header(h) if h.starts_with("Basic ")));
        assert_eq!(repos.0[1].login, Login::None);
    }

    fn package(declared: &str, installed: Option<&str>) -> Package {
        Package {
            name: "org.demo:lib".into(),
            section: pkgfussel_core::Section::Dependencies,
            declared: declared.into(),
            source: Source::Registry { name: "org.demo:lib".into(), range: declared.into() },
            installed: installed.map(Into::into),
            description: None,
            platforms: Vec::new(),
        }
    }

    #[test]
    fn status_with_maven_versions() {
        let versions: Vec<Version> = ["1.0", "1.1", "1.1.1", "1.2-RC1", "2.0-M1", "2.0", "2.1.0"]
            .iter()
            .map(|v| Version::parse(v).unwrap())
            .collect();
        let s = status_of(&package("1.1", Some("1.1")), &versions);
        assert_eq!((s.latest.as_deref(), s.update), (Some("2.1.0"), UpdateKind::Major));
        assert_eq!((s.wanted.as_deref(), s.wanted_update), (Some("1.1"), UpdateKind::None));
        assert_eq!((s.newest_patch.as_deref(), s.newest_minor.as_deref()), (Some("1.1.1"), Some("1.1.1")));
        let s = status_of(&package("[1.0,2.0)", None), &versions);
        assert_eq!(s.wanted.as_deref(), Some("1.1.1"));
        let lines: Vec<Version> = ["31.0-jre", "31.0-android", "33.0-jre", "33.1-android"]
            .iter()
            .map(|v| Version::parse(v).unwrap())
            .collect();
        let s = status_of(&package("31.0-android", Some("31.0-android")), &lines);
        assert_eq!(s.latest.as_deref(), Some("33.1-android"));
    }
}
