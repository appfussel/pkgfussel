//! Against the real npm registry and GitHub; run with `cargo test -p pkgfussel-node -- --ignored`.

use pkgfussel_core::{Ecosystem, Net, NotesSource, Severity, UpdateKind};
use pkgfussel_node::NodeEcosystem;
use std::path::Path;
use std::time::Duration;

fn net(dir: &Path) -> Net {
    let token = std::env::var("GITHUB_TOKEN").ok();
    Net::new(Net::client().unwrap(), dir.to_owned(), Duration::from_secs(3600), token)
}

fn this_project() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[tokio::test]
#[ignore = "network"]
async fn updates_of_this_project() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let workspace = NodeEcosystem.workspaces(this_project()).unwrap().remove(0);
    let packages = NodeEcosystem.packages(&workspace).unwrap();
    let report = NodeEcosystem.updates(&net, this_project(), &packages, false).await.unwrap();
    assert!(!report.stale);
    for s in &report.packages {
        println!(
            "{:<32} latest {:<10} wanted {:<10} {:?}/{:?} {:?}",
            s.name,
            s.latest.as_deref().unwrap_or("-"),
            s.wanted.as_deref().unwrap_or("-"),
            s.update,
            s.wanted_update,
            s.error
        );
        assert!(s.error.is_none(), "{}: {:?}", s.name, s.error);
        assert!(s.latest.is_some(), "{}", s.name);
    }
    // A second run comes from the cache.
    let again = NodeEcosystem.updates(&net, this_project(), &packages, false).await.unwrap();
    assert_eq!(again, report);
}

#[tokio::test]
#[ignore = "network"]
async fn monorepo_release_notes_from_github() {
    let cache = tempfile::tempdir().unwrap();
    let notes = NodeEcosystem
        .release_notes(&net(cache.path()), this_project(), "svelte", Some("5.0.0"), "5.0.5", false)
        .await
        .unwrap();
    println!("{:?} {:?} {:?}", notes.source, notes.url, notes.message);
    for n in &notes.notes {
        println!("{} | {} | {:?}", n.version, n.title, n.date);
    }
    assert!(!notes.notes.is_empty(), "{:?}", notes.message);
    assert_eq!(notes.notes[0].version, "5.0.5");
    assert!(notes.notes.iter().all(|n| n.version != "5.0.0"));
    assert!(matches!(notes.source, Some(NotesSource::GithubReleases | NotesSource::Changelog)));
}

#[tokio::test]
#[ignore = "network"]
async fn details_and_unknown_package() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let details = NodeEcosystem.details(&net, this_project(), "left-pad", false).await.unwrap();
    println!("{:?} {:?} {:?} {}", details.latest, details.repository, details.page, details.versions.len());
    assert_eq!(details.versions[0].version, details.latest.clone().unwrap());
    assert_eq!(details.repository.as_deref(), Some("https://github.com/stevemao/left-pad"));

    let missing =
        NodeEcosystem.details(&net, this_project(), "pkgfussel-surely-not-a-package-name-0", false).await.unwrap_err();
    assert_eq!(missing.kind, pkgfussel_core::ErrorKind::NotFound);
    assert_eq!(UpdateKind::None, UpdateKind::default());
}

#[tokio::test]
#[ignore = "network"]
async fn advisories_of_old_versions() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let packages = vec![
        ("lodash".to_owned(), vec!["4.17.15".to_owned(), "4.17.21".to_owned()]),
        ("left-pad".to_owned(), vec!["1.3.0".to_owned()]),
    ];
    let found = NodeEcosystem.advisories(&net, this_project(), &packages, false).await;
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    let old = found.found.iter().find(|f| f.name == "lodash" && f.version == "4.17.15").expect("lodash 4.17.15");
    assert!(old.advisories.iter().any(|a| a.severity >= Severity::High && a.id.starts_with("GHSA-")));
    // Each is fixed in a later release; 4.17.21 does not fix all of them.
    assert!(old.advisories.iter().all(|a| a.fixed.is_some()));
    assert!(old.fix.is_some());
    // A newer version has fewer of them, and each one names a range that holds it.
    let newer =
        found.found.iter().find(|f| f.name == "lodash" && f.version == "4.17.21").map_or(0, |f| f.advisories.len());
    assert!(newer < old.advisories.len());
    assert!(!found.found.iter().any(|f| f.name == "left-pad"));
}

#[tokio::test]
#[ignore = "network"]
async fn notes_without_github() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path()).with_github(false);
    // @tauri-apps/api ships its CHANGELOG.md; nothing goes to GitHub.
    let notes = NodeEcosystem
        .release_notes(&net, this_project(), "@tauri-apps/api", Some("2.0.0"), "2.1.0", false)
        .await
        .unwrap();
    println!("{:?} {} {:?}", notes.source, notes.notes.len(), notes.message);
    assert_eq!(notes.source, Some(NotesSource::Changelog));
    let none =
        NodeEcosystem.release_notes(&net, this_project(), "svelte", Some("5.0.0"), "5.1.0", false).await.unwrap();
    assert!(none.message.is_some_and(|m| m.contains("turned off")));
}

#[tokio::test]
#[ignore = "network"]
async fn searching_the_registry() {
    let dir = tempfile::tempdir().unwrap();
    let hits = NodeEcosystem.search(&net(dir.path()), this_project(), "svelte", false).await.unwrap();
    assert!(hits.iter().take(3).any(|h| h.name == "svelte"), "{hits:?}");
    assert!(hits.iter().all(|h| !h.name.is_empty()));
    assert!(NodeEcosystem.search(&net(dir.path()), this_project(), "  ", false).await.unwrap().is_empty());
}
