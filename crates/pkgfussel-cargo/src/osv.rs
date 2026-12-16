//! Known vulnerabilities of crates, from the OSV export for crates.io: the RustSec advisory
//! database and GitHub's advisories in one zip.

use pkgfussel_core::osv::{self, Affected};
use pkgfussel_core::{Advisories, Net, Vulnerable};
use semver::Version;

const EXPORT: &str = "https://osv-vulnerabilities.storage.googleapis.com/crates.io/all.zip";

fn parse(text: &str) -> Option<Version> {
    Version::parse(text).ok()
}

pub async fn advisories(net: &Net, packages: &[(String, Vec<String>)], refresh: bool) -> Advisories {
    let fetched = match net.get(EXPORT, "application/zip", None, refresh).await {
        Ok(f) => f,
        Err(e) => {
            return Advisories {
                problems: vec![format!("The advisory database: {}", e.message)],
                ..Default::default()
            };
        }
    };
    match osv::check(&fetched.body, packages, parse) {
        Ok(found) => {
            let mut fixed = Vec::new();
            for (found, affected) in found {
                fixed.push(with_fixes(net, found, &affected).await);
            }
            Advisories { found: fixed, problems: Vec::new(), stale: fetched.stale }
        }
        Err(e) => {
            Advisories { problems: vec![format!("The advisory database cannot be read: {e}")], ..Default::default() }
        }
    }
}

/// Which newer releases each advisory no longer concerns; pre-releases only after a pre-release.
async fn with_fixes(net: &Net, found: Vulnerable, affected: &[Affected]) -> Vulnerable {
    let Ok(installed) = Version::parse(&found.version) else { return found };
    let Some(published) = crate::registry::published(net, &found.name).await else { return found };
    let published: Vec<Version> =
        published.into_iter().filter(|v| v.pre.is_empty() || !installed.pre.is_empty()).collect();
    found.with_fixes(&installed, &published, |i, v| osv::affects(&affected[i], &v.to_string(), v, parse))
}
