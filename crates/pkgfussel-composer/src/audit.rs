//! Known vulnerabilities from the advisory database of each repository, the one `composer audit`
//! asks: Packagist's for packages from packagist.org.

use crate::auth::host;
use crate::registry::Release;
use crate::repos::Repos;
use crate::version::{Constraint, Stability, Version};
use pkgfussel_core::{Advisories, Advisory, Error, Net, Severity, Vulnerable, query_text};
use serde::Deserialize;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

/// Names per request, to keep the address short.
const CHUNK: usize = 40;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Answer {
    advisories: BTreeMap<String, Vec<Found>>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default, rename_all = "camelCase")]
struct Found {
    advisory_id: String,
    remote_id: Option<String>,
    title: String,
    link: Option<String>,
    cve: Option<String>,
    affected_versions: String,
    severity: Option<String>,
}

impl Found {
    fn advisory(&self) -> Advisory {
        let id = self.cve.clone().or_else(|| self.remote_id.clone()).filter(|i| !i.is_empty());
        Advisory {
            id: id.unwrap_or_else(|| self.advisory_id.clone()),
            title: self.title.trim().to_owned(),
            url: self.link.clone().filter(|l| !l.is_empty()),
            severity: severity(self.severity.as_deref()),
            vulnerable: self.affected_versions.replace('|', " || ").replace(',', ", "),
            cvss: None,
            cwe: Vec::new(),
            fixed: None,
        }
    }
}

fn severity(text: Option<&str>) -> Severity {
    match text.map(str::to_ascii_lowercase).as_deref() {
        Some("low") => Severity::Low,
        Some("high") => Severity::High,
        Some("critical") => Severity::Critical,
        _ => Severity::Moderate,
    }
}

/// The advisories of the installed versions of `packages`, each asked of the repository it comes
/// from, so no name goes anywhere else; branches like `dev-main` cannot be checked.
pub async fn advisories(net: &Net, repos: &Repos, packages: &[(String, Vec<String>)], refresh: bool) -> Advisories {
    let mut out = Advisories::default();
    let mut by_repo: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for (name, _) in packages {
        if let Ok(found) = repos.releases(net, name, false).await {
            by_repo.entry(found.repo).or_default().push(name);
        }
    }
    let mut known: BTreeMap<String, Vec<Found>> = BTreeMap::new();
    for (i, names) in by_repo {
        let repo = &repos.list[i];
        let Some(api) = &repo.advisories else {
            out.problems.push(format!(
                "{} offers no advisories; {} packages from it are not checked",
                host(&repo.url),
                names.len()
            ));
            continue;
        };
        for chunk in names.chunks(CHUNK) {
            let query: Vec<String> = chunk.iter().map(|n| format!("packages%5B%5D={}", query_text(n))).collect();
            let separator = if api.contains('?') { '&' } else { '?' };
            let url = format!("{api}{separator}{}", query.join("&"));
            match repo
                .get_json(net, &url, refresh)
                .await
                .and_then(|v| serde_json::from_value::<Answer>(v).map_err(|e| Error::invalid(format!("{url}: {e}"))))
            {
                Ok(answer) => {
                    for (name, found) in answer.advisories {
                        known.entry(name.to_ascii_lowercase()).or_default().extend(found);
                    }
                }
                Err(e) => out.problems.push(format!("Advisories from {}: {}", host(&repo.url), e.message)),
            }
        }
    }
    for (name, versions) in packages {
        let Some(found) = known.get(&name.to_ascii_lowercase()) else { continue };
        for version in versions {
            let Some(parsed) = Version::parse(version) else { continue };
            let affecting: Vec<(&Found, Constraint)> = found
                .iter()
                .filter_map(|f| Some((f, Constraint::parse(&f.affected_versions)?)))
                .filter(|(_, c)| c.matches(&parsed))
                .collect();
            if affecting.is_empty() {
                continue;
            }
            let advisories = affecting.iter().map(|(f, _)| f.advisory()).collect();
            let vulnerable = Vulnerable { name: name.clone(), version: version.clone(), advisories, fix: None };
            let published = match repos.releases(net, name, false).await {
                Ok(found) => newer_choices(&parsed, &found.releases),
                Err(_) => Vec::new(),
            };
            let installed = Labeled(parsed, version.clone());
            out.found.push(vulnerable.with_fixes(&installed, &published, |i, v| affecting[i].1.matches(&v.0)));
        }
    }
    out
}

/// The releases a fix can be, as stable as the installed one at least.
fn newer_choices(installed: &Version, releases: &[Release]) -> Vec<Labeled> {
    releases
        .iter()
        .filter_map(|r| Some(Labeled(r.parsed.clone()?, r.version.clone())))
        .filter(|l| l.0.stability >= installed.stability.min(Stability::Stable))
        .collect()
}

/// A version that shows as it was published, `v8.0.0` too.
#[derive(PartialEq, Eq)]
struct Labeled(Version, String);

impl Ord for Labeled {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

impl PartialOrd for Labeled {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Labeled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.1.trim_start_matches('v'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advisories_read_like_composer_audit() {
        let found: Found = serde_json::from_str(
            r#"{"advisoryId":"PKSA-1","remoteId":"GHSA-x","title":" Header injection ","link":"https://example.org",
                "cve":null,"affectedVersions":">=7.3.0,<7.17.1|>=8.0.0,<8.6.1","severity":"medium"}"#,
        )
        .unwrap();
        let advisory = found.advisory();
        assert_eq!((advisory.id.as_str(), advisory.title.as_str()), ("GHSA-x", "Header injection"));
        assert_eq!(advisory.severity, Severity::Moderate);
        assert_eq!(advisory.vulnerable, ">=7.3.0, <7.17.1 || >=8.0.0, <8.6.1");
        let affected = Constraint::parse(&found.affected_versions).unwrap();
        assert!(affected.matches(&Version::parse("7.5.0").unwrap()));
        assert!(!affected.matches(&Version::parse("7.17.1").unwrap()));
        assert!(affected.matches(&Version::parse("v8.0.0").unwrap()));
    }
}
