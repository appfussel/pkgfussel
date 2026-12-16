//! Release notes from GitHub Releases or a CHANGELOG.md, for any ecosystem.

use crate::{ErrorKind, Net, NotesSource, ReleaseNote, ReleaseNotes, Result};
use semver::Version;
use serde::Deserialize;

/// The versions whose notes are shown: after `from` up to and including `to`; only `to` without `from`.
#[derive(Clone, Debug)]
pub struct Between {
    from: Option<Version>,
    to: Version,
}

impl Between {
    /// `None` when `to` is no version.
    pub fn new(from: Option<&str>, to: &str) -> Option<Self> {
        Some(Self { from: from.and_then(parse), to: parse(to)? })
    }

    /// Whether `version` is older than everything in the range.
    pub fn is_below(&self, version: &Version) -> bool {
        version <= self.from.as_ref().unwrap_or(&self.to) && version != &self.to
    }

    /// `1.2.3` or `1.2.3 and 2.0.0`, for messages.
    pub fn describe(&self) -> String {
        match &self.from {
            Some(from) => format!("{from} and {}", self.to),
            None => self.to.to_string(),
        }
    }

    pub fn contains(&self, version: &Version) -> bool {
        match &self.from {
            Some(from) => version > from && version <= &self.to,
            None => version == &self.to,
        }
    }
}

fn parse(text: &str) -> Option<Version> {
    Version::parse(text.trim().trim_start_matches(['v', 'V', '='])).ok()
}

/// `owner` and `repo` of a GitHub repository URL in any of the forms package manifests use.
pub fn github_repo(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let path = if let Some(rest) = url.strip_prefix("github:") {
        rest
    } else if let Some(at) = url.find("github.com") {
        url[at + "github.com".len()..].trim_start_matches([':', '/'])
    } else if !url.contains(':') && url.matches('/').count() == 1 {
        // Shorthand `owner/repo`.
        url
    } else {
        return None;
    };
    let mut parts = path.split(['/', '#', '?']);
    let owner = parts.next().filter(|s| !s.is_empty())?;
    let repo = parts.next().map(|r| r.trim_end_matches(".git")).filter(|s| !s.is_empty())?;
    Some((owner.to_owned(), repo.to_owned()))
}

/// The repository as a page to open in a browser.
pub fn repository_page(url: &str) -> Option<String> {
    if let Some((owner, repo)) = github_repo(url) {
        return Some(format!("https://github.com/{owner}/{repo}"));
    }
    let url = url.trim().trim_start_matches("git+");
    let url = url.strip_suffix(".git").unwrap_or(url);
    if url.starts_with("https://") || url.starts_with("http://") { Some(url.to_owned()) } else { None }
}

/// A place release notes may be found, tried in the order given.
pub enum Place {
    /// A changelog already at hand, e.g. from the published package; `page` is where to read on.
    Text {
        text: String,
        page: Option<String>,
    },
    /// A changelog to fetch from `url`.
    Changelog {
        url: String,
        page: String,
    },
    GithubReleases {
        owner: String,
        repo: String,
    },
}

/// The notes from the first place that has some for `between`; `package` tells the releases of a
/// monorepo apart and `repository` is linked when nothing is found.
pub async fn first_found(
    net: &Net,
    package: &str,
    between: &Between,
    places: Vec<Place>,
    repository: Option<String>,
    refresh: bool,
) -> ReleaseNotes {
    let mut problem = None;
    let mut github_off = false;
    for place in places {
        let (found, source, url) = match place {
            Place::Text { text, page } => (Ok(changelog(&text, between)), NotesSource::Changelog, page),
            Place::Changelog { url, page } => {
                let text = net.get(&url, "text/markdown, text/plain, */*", None, refresh).await;
                (
                    text.map(|f| changelog(&String::from_utf8_lossy(&f.body), between)),
                    NotesSource::Changelog,
                    Some(page),
                )
            }
            Place::GithubReleases { owner, repo } => (
                github_releases(net, &owner, &repo, package, between, refresh).await,
                NotesSource::GithubReleases,
                Some(format!("https://github.com/{owner}/{repo}/releases")),
            ),
        };
        match found {
            Ok(notes) if !notes.is_empty() => return ReleaseNotes { notes, source: Some(source), url, message: None },
            Ok(_) => {}
            Err(e) if e.kind == ErrorKind::Unsupported => github_off = true,
            Err(e) if e.kind == ErrorKind::NotFound => {}
            Err(e) => problem = problem.or(Some(e.message)),
        }
    }
    let message = problem.unwrap_or_else(|| {
        let range = between.describe();
        if github_off {
            format!("The package has no changelog for {range}; release notes from GitHub are turned off in Settings")
        } else {
            format!("No release notes found for {range}")
        }
    });
    ReleaseNotes {
        message: Some(message),
        url: repository.as_deref().and_then(repository_page),
        ..ReleaseNotes::default()
    }
}

/// The changelog places of a GitHub repository: the package's own folder first, then the root.
pub fn github_changelogs(owner: &str, repo: &str, folder: Option<&str>) -> Vec<Place> {
    let folder = folder.map(|f| f.trim_matches('/')).filter(|f| !f.is_empty() && *f != ".");
    folder
        .map(|f| format!("{f}/CHANGELOG.md"))
        .into_iter()
        .chain(["CHANGELOG.md".to_owned()])
        .map(|path| Place::Changelog {
            url: format!("https://raw.githubusercontent.com/{owner}/{repo}/HEAD/{path}"),
            page: format!("https://github.com/{owner}/{repo}/blob/HEAD/{path}"),
        })
        .collect()
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
}

/// Pages of 100 releases read at most; a busy monorepo has many releases per package.
const MAX_PAGES: u32 = 10;

/// The GitHub releases of `owner/repo` that belong to `package` and fall in `between`, newest first.
/// In a monorepo, tags like `name@1.2.3` say which package a release is for. GitHub lists the
/// newest first by date, so reading stops at a page that is wholly below the range; a single old
/// version does not stop it, since maintenance releases of older lines come in between.
pub async fn github_releases(
    net: &Net,
    owner: &str,
    repo: &str,
    package: &str,
    between: &Between,
    refresh: bool,
) -> Result<Vec<ReleaseNote>> {
    let mut notes: Vec<(Version, ReleaseNote)> = Vec::new();
    for page in 1..=MAX_PAGES {
        let url = format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=100&page={page}");
        let releases: Vec<Release> = net.github(&url, refresh).await?.json(&url)?;
        let full = releases.len() == 100;
        let (mut seen, mut below) = (0, 0);
        for r in releases.into_iter().filter(|r| !r.draft) {
            let Some(version) = tag_version(&r.tag_name, package) else { continue };
            seen += 1;
            below += usize::from(between.is_below(&version));
            if !between.contains(&version) {
                continue;
            }
            let title = r.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| r.tag_name.clone());
            let note = ReleaseNote {
                version: version.to_string(),
                title,
                date: r.published_at,
                body: r.body.unwrap_or_default(),
                url: r.html_url,
            };
            notes.push((version, note));
        }
        if !full || seen > 0 && below == seen {
            break;
        }
    }
    notes.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(notes.into_iter().map(|(_, n)| n).collect())
}

/// The version of a release tag: `v1.2.3`, `1.2.3`, or `name@1.2.3` (only for `package`).
fn tag_version(tag: &str, package: &str) -> Option<Version> {
    match tag.rfind('@').filter(|&at| at > 0) {
        Some(at) if &tag[..at] != package => None,
        Some(at) => parse(&tag[at + 1..]),
        None => parse(tag),
    }
}

/// The sections of a CHANGELOG.md whose heading names a version in `between`, newest first.
pub fn changelog(text: &str, between: &Between) -> Vec<ReleaseNote> {
    let mut sections: Vec<(Version, String, Vec<&str>)> = Vec::new();
    let mut current: Option<usize> = None;
    for line in text.lines() {
        let heading = line.trim_start().starts_with('#');
        if heading && let Some(version) = version_in(line) {
            let title = line.trim_start().trim_start_matches('#').trim().to_owned();
            sections.push((version, title, Vec::new()));
            current = Some(sections.len() - 1);
            continue;
        }
        if let Some(i) = current {
            sections[i].2.push(line);
        }
    }
    let mut notes: Vec<(Version, ReleaseNote)> = sections
        .into_iter()
        .filter(|(v, ..)| between.contains(v))
        .map(|(version, title, lines)| {
            let note = ReleaseNote {
                version: version.to_string(),
                title,
                date: None,
                body: lines.join("\n").trim().to_owned(),
                url: None,
            };
            (version, note)
        })
        .collect();
    notes.sort_by(|a, b| b.0.cmp(&a.0));
    // A changelog can list a version twice; the first one wins.
    notes.dedup_by(|a, b| a.0 == b.0);
    notes.into_iter().map(|(_, n)| n).collect()
}

/// The first `1.2.3` or `1.2.3-pre.1` in a line.
fn version_in(line: &str) -> Option<Version> {
    let bytes = line.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        // Not inside a word or a longer number; `v1.2.3` counts.
        let starts_token = |at: usize| at == 0 || !bytes[at - 1].is_ascii_alphanumeric() && bytes[at - 1] != b'.';
        let after_v = start > 0 && matches!(bytes[start - 1], b'v' | b'V') && starts_token(start - 1);
        if bytes[start].is_ascii_digit() && (starts_token(start) || after_v) {
            let end = line[start..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '+'))
                .map_or(line.len(), |n| start + n);
            let candidate = line[start..end].trim_end_matches(['.', '-']);
            if let Ok(version) = Version::parse(candidate) {
                return Some(version);
            }
        }
        start += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_urls() {
        let want = Some(("owner".to_owned(), "repo".to_owned()));
        for url in [
            "git+https://github.com/owner/repo.git",
            "https://github.com/owner/repo",
            "git://github.com/owner/repo.git",
            "git@github.com:owner/repo.git",
            "github:owner/repo",
            "owner/repo",
            "https://github.com/owner/repo/tree/main/packages/x",
        ] {
            assert_eq!(github_repo(url), want, "{url}");
        }
        assert_eq!(github_repo("https://gitlab.com/owner/repo"), None);
        assert_eq!(
            repository_page("git+https://gitlab.com/owner/repo.git").as_deref(),
            Some("https://gitlab.com/owner/repo")
        );
    }

    #[test]
    fn tags() {
        assert_eq!(tag_version("v1.2.3", "x"), Version::parse("1.2.3").ok());
        assert_eq!(tag_version("@scope/x@2.0.0", "@scope/x"), Version::parse("2.0.0").ok());
        assert_eq!(tag_version("other@2.0.0", "x"), None);
        assert_eq!(tag_version("nightly", "x"), None);
    }

    #[test]
    fn between() {
        let b = Between::new(Some("1.0.0"), "1.2.0").unwrap();
        let v = |s| Version::parse(s).unwrap();
        assert!(!b.contains(&v("1.0.0")));
        assert!(b.contains(&v("1.0.1")));
        assert!(b.contains(&v("1.2.0")));
        assert!(!b.contains(&v("1.2.1")));
        assert!(b.is_below(&v("1.0.0")) && !b.is_below(&v("1.1.0")));
        let only = Between::new(None, "v2.0.0").unwrap();
        assert!(only.is_below(&v("1.9.0")) && !only.is_below(&v("2.0.0")));
        assert!(only.contains(&v("2.0.0")) && !only.contains(&v("1.9.0")));
    }

    #[test]
    fn changelog_sections() {
        let text = "# Changelog\n\n## [1.3.0](https://x/compare/v1.2.0...v1.3.0) (2024-01-02)\n\n- New thing\n\n### Bug Fixes\n\n- Fixed\n\n## 1.2.0 - 2023-12-01\n\n- Older\n\n## v1.1.0\n\n- Oldest\n";
        let notes = changelog(text, &Between::new(Some("1.1.0"), "1.3.0").unwrap());
        assert_eq!(notes.iter().map(|n| n.version.as_str()).collect::<Vec<_>>(), ["1.3.0", "1.2.0"]);
        // Sub-headings without a version stay in their release.
        assert!(notes[0].body.contains("### Bug Fixes") && notes[0].body.contains("- Fixed"), "{}", notes[0].body);
        assert_eq!(notes[1].body, "- Older");
    }

    #[test]
    fn versions_in_headings() {
        assert_eq!(version_in("## [2.0.0-beta.1] - 2024"), Version::parse("2.0.0-beta.1").ok());
        assert_eq!(version_in("## Version 10.12.3."), Version::parse("10.12.3").ok());
        assert_eq!(version_in("## Unreleased"), None);
        assert_eq!(version_in("## 2024.01"), None);
    }
}
