use crate::npmrc::Registries;
use nodejs_semver::{Range, Version};
use pkgfussel_core::{Advisories, Advisory, ErrorKind, Net, Severity, Vulnerable};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// One entry of the bulk advisory answer, as npm's registry sends it.
#[derive(Deserialize)]
struct Bulk {
    id: serde_json::Value,
    title: String,
    url: Option<String>,
    severity: Severity,
    vulnerable_versions: String,
    #[serde(default)]
    cwe: Vec<String>,
    cvss: Option<Cvss>,
}

#[derive(Deserialize)]
struct Cvss {
    score: Option<f64>,
}

/// Asks each registry about its own packages only, the way `npm audit` does; nothing about a
/// package goes to a registry it does not come from.
pub async fn advisories(net: &Net, root: &Path, packages: &[(String, Vec<String>)], refresh: bool) -> Advisories {
    let registries = Registries::load(root).await;
    let mut by_registry: BTreeMap<&str, Vec<&(String, Vec<String>)>> = BTreeMap::new();
    for p in packages {
        by_registry.entry(registries.for_package(&p.0)).or_default().push(p);
    }
    let mut out = Advisories::default();
    for (registry, packages) in by_registry {
        let body: BTreeMap<&str, &Vec<String>> = packages.iter().map(|(n, v)| (n.as_str(), v)).collect();
        let Ok(body) = serde_json::to_vec(&body) else { continue };
        let url = format!("{registry}/-/npm/v1/security/advisories/bulk");
        let auth = registries.auth_for(&packages[0].0);
        let fetched = match net.post_json(&url, body, auth.as_deref(), refresh).await {
            Ok(fetched) => fetched,
            // Most private registries have no audit; that is no error worth a warning.
            Err(e) if e.kind == ErrorKind::NotFound => {
                out.problems.push(format!("{} has no vulnerability data", host(registry)));
                continue;
            }
            Err(e) => {
                out.problems.push(e.message);
                continue;
            }
        };
        out.stale |= fetched.stale;
        let answer: HashMap<String, Vec<Bulk>> = match fetched.json(&url) {
            Ok(answer) => answer,
            Err(e) => {
                out.problems.push(e.message);
                continue;
            }
        };
        for (name, versions) in packages.iter().map(|(n, v)| (n, v)) {
            let Some(found) = answer.get(name) else { continue };
            for version in versions {
                let affecting: Vec<Advisory> =
                    found.iter().filter(|b| affects(&b.vulnerable_versions, version)).map(advisory).collect();
                if !affecting.is_empty() {
                    out.found.push(Vulnerable {
                        name: name.clone(),
                        version: version.clone(),
                        advisories: affecting,
                        fix: None,
                    });
                }
            }
        }
    }
    let mut fixed = Vec::new();
    for found in std::mem::take(&mut out.found) {
        fixed.push(with_fixes(net, &registries, found).await);
    }
    out.found = fixed;
    out
}

/// Which newer releases each advisory no longer concerns; pre-releases only after a pre-release.
async fn with_fixes(net: &Net, registries: &Registries, found: Vulnerable) -> Vulnerable {
    let Ok(installed) = Version::parse(&found.version) else { return found };
    let Some(published) = crate::registry::published(net, registries, &found.name).await else { return found };
    let published: Vec<Version> =
        published.into_iter().filter(|v| !v.is_prerelease() || installed.is_prerelease()).collect();
    let ranges: Vec<Option<Range>> = found.advisories.iter().map(|a| Range::parse(&a.vulnerable).ok()).collect();
    found.with_fixes(&installed, &published, |i, v| {
        ranges[i].as_ref().is_none_or(|r| r.satisfies_with_prerelease(v, true))
    })
}

/// Whether `version` is in `range`; prereleases count too, as an advisory means them.
fn affects(range: &str, version: &str) -> bool {
    let (Ok(range), Ok(version)) = (Range::parse(range), Version::parse(version)) else { return false };
    range.satisfies_with_prerelease(&version, true)
}

fn advisory(b: &Bulk) -> Advisory {
    let id = match &b.id {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let ghsa = b.url.as_deref().and_then(|u| u.rsplit('/').next()).filter(|s| s.starts_with("GHSA-"));
    Advisory {
        id: ghsa.map_or(id, str::to_owned),
        title: b.title.clone(),
        url: b.url.clone(),
        severity: b.severity,
        vulnerable: b.vulnerable_versions.clone(),
        cvss: b.cvss.as_ref().and_then(|c| c.score).filter(|s| *s > 0.0),
        cwe: b.cwe.clone(),
        fixed: None,
    }
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_of_advisories() {
        assert!(affects("<4.17.21", "4.17.15"));
        assert!(!affects("<4.17.21", "4.17.21"));
        assert!(affects(">=4.0.0 <=4.17.23", "4.17.21"));
        assert!(affects("<2.0.0", "1.5.0-beta.1"));
        assert!(!affects("not a range", "1.0.0"));
    }

    #[test]
    fn answers_are_read() {
        let text = r#"[{"id":1106913,"url":"https://github.com/advisories/GHSA-35jh-r3h4-6jhm","title":"Command Injection in lodash","severity":"high","vulnerable_versions":"<4.17.21","cwe":["CWE-77"],"cvss":{"score":7.2,"vectorString":"x"}},
                       {"id":2,"url":null,"title":"Old","severity":"low","vulnerable_versions":"<1.0.0","cwe":[],"cvss":{"score":0,"vectorString":null}}]"#;
        let bulk: Vec<Bulk> = serde_json::from_str(text).unwrap();
        let a = advisory(&bulk[0]);
        assert_eq!((a.id.as_str(), a.severity, a.cvss), ("GHSA-35jh-r3h4-6jhm", Severity::High, Some(7.2)));
        let b = advisory(&bulk[1]);
        assert_eq!((b.id.as_str(), b.cvss), ("2", None));
    }
}
