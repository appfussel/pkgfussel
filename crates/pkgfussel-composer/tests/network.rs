//! Against Packagist and GitHub; run with `cargo test -p pkgfussel-composer -- --ignored`.

use pkgfussel_composer::ComposerEcosystem;
use pkgfussel_core::{Ecosystem, Net, UpdateKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn net(dir: &Path) -> Net {
    Net::new(Net::client().unwrap(), dir.to_owned(), Duration::from_secs(3600), std::env::var("GITHUB_TOKEN").ok())
}

fn fixture(name: &str) -> PathBuf {
    dunce::canonicalize(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)).unwrap()
}

#[tokio::test]
#[ignore = "network"]
async fn updates_from_packagist() {
    let root = fixture("composer");
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let workspace = &ComposerEcosystem.workspaces(&root).unwrap()[0];
    let packages = ComposerEcosystem.packages(workspace).unwrap();
    let report = ComposerEcosystem.updates(&net, &root, &packages, false).await.unwrap();
    for (p, s) in packages.iter().zip(&report.packages) {
        println!(
            "{:<18} {:<10} installed {:<10} wanted {:<10} latest {:<10} {:?} {:?}",
            p.name,
            p.declared,
            p.installed.as_deref().unwrap_or("-"),
            s.wanted.as_deref().unwrap_or("-"),
            s.latest.as_deref().unwrap_or("-"),
            s.update,
            s.error
        );
    }
    let status = |name: &str| report.packages.iter().find(|s| s.name == name).unwrap();
    let monolog = status("monolog/monolog");
    assert!(monolog.error.is_none());
    assert!(monolog.wanted.as_deref().is_some_and(|v| v.starts_with("3.")));
    assert!(matches!(monolog.wanted_update, UpdateKind::Minor | UpdateKind::Patch));
    assert!(status("Psr/Log").latest.is_some());
    assert!(status("php").latest.is_none() && status("php").error.is_none());
}

#[tokio::test]
#[ignore = "network"]
async fn details_notes_and_search() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let root = fixture("composer");
    let details = ComposerEcosystem.details(&net, &root, "monolog/monolog", false).await.unwrap();
    println!("{:?} {:?} {:?} {}", details.license, details.repository, details.latest, details.versions.len());
    assert_eq!(details.license.as_deref(), Some("MIT"));
    assert_eq!(details.repository.as_deref(), Some("https://github.com/Seldaek/monolog"));
    assert!(details.versions.len() > 50);
    assert!(details.versions.iter().any(|v| v.version == "1.0.0"));

    let notes =
        ComposerEcosystem.release_notes(&net, &root, "monolog/monolog", Some("3.4.0"), "3.5.0", false).await.unwrap();
    println!("{:?} {:?} {:?}", notes.source, notes.message, notes.notes.iter().map(|n| &n.version).collect::<Vec<_>>());
    assert!(notes.notes.iter().any(|n| n.version == "3.5.0"));

    let hits = ComposerEcosystem.search(&net, &root, "monolog", false).await.unwrap();
    assert_eq!(hits.first().map(|h| h.name.as_str()), Some("monolog/monolog"));
}

#[tokio::test]
#[ignore = "network"]
async fn advisories_of_an_old_guzzle() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let root = fixture("composer");
    let packages = [
        ("guzzlehttp/guzzle".to_owned(), vec!["7.0.0".to_owned(), "v7.99.0".to_owned()]),
        ("psr/log".to_owned(), vec!["3.0.2".to_owned()]),
    ];
    let found = ComposerEcosystem.advisories(&net, &root, &packages, false).await;
    for f in &found.found {
        for a in &f.advisories {
            println!(
                "{} {} {} {:?} {} | {} fixed in {:?}",
                f.name, f.version, a.id, a.severity, a.title, a.vulnerable, a.fixed
            );
        }
    }
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    let versions: Vec<_> =
        found.found.iter().map(|f| (f.name.as_str(), f.version.as_str(), !f.advisories.is_empty())).collect();
    assert_eq!(versions, [("guzzlehttp/guzzle", "7.0.0", true)]);
    // Every one of them is fixed in some 7.x, and one release fixes them all.
    assert!(found.found[0].advisories.iter().all(|a| a.fixed.as_deref().is_some_and(|v| v.starts_with("7."))));
    assert!(found.found[0].fix.is_some());
}
