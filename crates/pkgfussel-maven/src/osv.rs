//! Known vulnerabilities of Maven artifacts, from the OSV export for Maven: GitHub's advisories
//! and those of the OSV database in one zip.

use crate::registry::Repos;
use crate::version::Version;
use pkgfussel_core::osv::{self, Affected};
use pkgfussel_core::{Advisories, Net, Vulnerable};

const EXPORT: &str = "https://osv-vulnerabilities.storage.googleapis.com/Maven/all.zip";

pub async fn advisories(net: &Net, repos: &Repos, packages: &[(String, Vec<String>)], refresh: bool) -> Advisories {
    let fetched = match net.get(EXPORT, "application/zip", None, refresh).await {
        Ok(f) => f,
        Err(e) => {
            return Advisories {
                problems: vec![format!("The advisory database: {}", e.message)],
                ..Default::default()
            };
        }
    };
    match osv::check(&fetched.body, packages, Version::parse) {
        Ok(found) => {
            let mut fixed = Vec::new();
            for (found, affected) in found {
                fixed.push(with_fixes(net, repos, found, &affected).await);
            }
            Advisories { found: fixed, problems: Vec::new(), stale: fetched.stale }
        }
        Err(e) => {
            Advisories { problems: vec![format!("The advisory database cannot be read: {e}")], ..Default::default() }
        }
    }
}

/// Which newer releases each advisory no longer concerns: in the same line (`-jre`, `-android`),
/// pre-releases only after a pre-release.
async fn with_fixes(net: &Net, repos: &Repos, found: Vulnerable, affected: &[Affected]) -> Vulnerable {
    let Some(installed) = Version::parse(&found.version) else { return found };
    let Ok(published) = repos.versions(net, &found.name, false).await else { return found };
    let published: Vec<Version> = published
        .versions
        .into_iter()
        .filter(|v| v.flavor() == installed.flavor() && (!v.is_prerelease() || installed.is_prerelease()))
        .collect();
    found.with_fixes(&installed, &published, |i, v| osv::affects(&affected[i], &v.text, v, Version::parse))
}
