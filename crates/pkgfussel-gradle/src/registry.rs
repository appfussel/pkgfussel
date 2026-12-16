//! Updates, details and search through Maven repositories: those the build names, Maven Central,
//! and the Gradle Plugin Portal for plugins.

use crate::project;
use crate::script::{CENTRAL, PLUGIN_PORTAL};
use pkgfussel_core::{Net, Package, Result, Source, UpdateReport};
use pkgfussel_maven::registry::{self, Repos};
use std::path::Path;

pub fn repos(root: &Path) -> Repos {
    let mut urls = project::repositories(root);
    if urls.is_empty() {
        urls.push(CENTRAL.to_owned());
    }
    urls.push(PLUGIN_PORTAL.to_owned());
    Repos::plain(urls)
}

/// A Gradle version as a Maven requirement: `1.2.+` is `[1.2,1.3)`, `+` and `latest.release` any,
/// `1.0!!` strictly 1.0.
pub fn requirement(declared: &str) -> String {
    let declared = declared.trim().trim_end_matches("!!");
    if declared == "+" || declared.starts_with("latest.") {
        return "[0,)".to_owned();
    }
    if let Some(prefix) = declared.strip_suffix(".+") {
        let mut parts: Vec<String> = prefix.split('.').map(str::to_owned).collect();
        if let Some(last) = parts.last_mut().and_then(|l| l.parse::<u64>().ok().map(|n| (n + 1).to_string())) {
            let upper = [&parts[..parts.len() - 1], &[last]].concat().join(".");
            return format!("[{prefix},{upper})");
        }
    }
    declared.to_owned()
}

pub async fn updates(net: &Net, root: &Path, packages: &[Package], refresh: bool) -> Result<UpdateReport> {
    // Looked up by the artifact behind each, with ranges Maven understands.
    let lookups: Vec<Package> = packages
        .iter()
        .map(|p| {
            let name = match &p.source {
                Source::Registry { name, .. } => name.clone(),
                _ => p.name.clone(),
            };
            let declared = requirement(&p.declared);
            let source = match &p.source {
                Source::Registry { name, .. } => Source::Registry { name: name.clone(), range: declared.clone() },
                other => other.clone(),
            };
            Package { name, declared, source, ..p.clone() }
        })
        .collect();
    let mut report = registry::updates(net, &repos(root), &lookups, refresh).await?;
    for (status, package) in report.packages.iter_mut().zip(packages) {
        status.name = package.name.clone();
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradle_versions_as_maven_ranges() {
        assert_eq!(requirement("1.2.+"), "[1.2,1.3)");
        assert_eq!(requirement("2.+"), "[2,3)");
        assert_eq!(requirement("+"), "[0,)");
        assert_eq!(requirement("latest.release"), "[0,)");
        assert_eq!(requirement("1.7.36!!"), "1.7.36");
        assert_eq!(requirement("[1.0,2.0)"), "[1.0,2.0)");
    }
}
