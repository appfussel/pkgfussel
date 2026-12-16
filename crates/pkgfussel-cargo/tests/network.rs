//! Against crates.io and GitHub; run with `cargo test -p pkgfussel-cargo -- --ignored`.

use pkgfussel_cargo::CargoEcosystem;
use pkgfussel_core::{Ecosystem, Net, Section, Source};
use std::path::Path;
use std::time::Duration;

fn net(dir: &Path) -> Net {
    Net::new(Net::client().unwrap(), dir.to_owned(), Duration::from_secs(3600), std::env::var("GITHUB_TOKEN").ok())
}

fn this_project() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[tokio::test]
#[ignore = "network"]
async fn updates_of_this_project() {
    let root = dunce::canonicalize(this_project()).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    for workspace in CargoEcosystem.workspaces(&root).unwrap() {
        let packages = CargoEcosystem.packages(&workspace).unwrap();
        let report = CargoEcosystem.updates(&net, &root, &packages, false).await.unwrap();
        for (p, s) in packages.iter().zip(&report.packages) {
            println!(
                "{:<16} {:<24} {:<14} installed {:<10} wanted {:<10} latest {:<10} {:?}",
                workspace.name,
                p.name,
                p.declared,
                p.installed.as_deref().unwrap_or("-"),
                s.wanted.as_deref().unwrap_or("-"),
                s.latest.as_deref().unwrap_or("-"),
                s.error
            );
            if matches!(p.source, Source::Registry { .. }) {
                assert!(s.error.is_none(), "{}: {:?}", p.name, s.error);
                assert!(p.installed.is_some(), "{} is in Cargo.lock", p.name);
            }
        }
    }
}

#[tokio::test]
#[ignore = "network"]
async fn details_and_notes_of_a_crate() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let details = CargoEcosystem.details(&net, this_project(), "serde", false).await.unwrap();
    assert_eq!(details.page.as_deref(), Some("https://crates.io/crates/serde"));
    assert!(details.versions.len() > 100 && details.license.is_some());
    assert!(details.repository.as_deref().is_some_and(|r| r.starts_with("https://github.com/")));
    let notes =
        CargoEcosystem.release_notes(&net, this_project(), "serde", Some("1.0.200"), "1.0.210", false).await.unwrap();
    println!("{:?} {} notes {:?}", notes.source, notes.notes.len(), notes.message);
    assert!(!notes.notes.is_empty() || notes.message.is_some());
    let _ = Section::Dependencies;
}

#[tokio::test]
#[ignore = "network"]
async fn notes_without_github_come_from_the_crate() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path()).with_github(false);
    // tokio ships its CHANGELOG.md in the crate.
    let notes =
        CargoEcosystem.release_notes(&net, this_project(), "tokio", Some("1.40.0"), "1.41.0", false).await.unwrap();
    println!("{:?} {} {:?}", notes.source, notes.notes.len(), notes.message);
    assert_eq!(notes.source, Some(pkgfussel_core::NotesSource::Changelog));
    assert!(notes.notes.iter().any(|n| n.version == "1.41.0"));
    // serde has none: the message says why.
    let none =
        CargoEcosystem.release_notes(&net, this_project(), "serde", Some("1.0.200"), "1.0.210", false).await.unwrap();
    println!("{:?}", none.message);
    assert!(none.notes.is_empty() && none.message.is_some_and(|m| m.contains("turned off")));
}

#[test]
#[ignore = "reads the downloaded crates in ~/.cargo"]
fn sizes_of_this_project() {
    let root = this_project();
    let workspaces = CargoEcosystem.workspaces(root).unwrap();
    let app = workspaces.iter().find(|w| w.name == "pkgfussel").unwrap();
    let report = CargoEcosystem.sizes(root, app, &|_, _| {}).unwrap();
    let tokio = report.packages.iter().find(|p| p.entry.name == "tokio").unwrap();
    assert!(tokio.entry.size > 100_000 && tokio.installed >= tokio.entry.size, "{tokio:?}");
    let core = report.packages.iter().find(|p| p.entry.name == "pkgfussel-core").unwrap();
    assert!(core.linked);
    assert!(report.count > 100 && report.total > 10_000_000);
}

#[tokio::test]
#[ignore = "downloads the advisory database"]
async fn advisories_of_an_old_crate() {
    let dir = tempfile::tempdir().unwrap();
    let net = net(dir.path());
    let packages = [("time".to_owned(), vec!["0.1.40".to_owned(), "0.3.47".to_owned()])];
    let found = CargoEcosystem.advisories(&net, Path::new("."), &packages, false).await;
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    let old = found.found.iter().find(|f| f.version == "0.1.40").expect("time 0.1 has advisories");
    // RUSTSEC-2020-0071 and its GitHub twin count once.
    let ids: Vec<_> = old.advisories.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["RUSTSEC-2020-0071"]);
    // The advisory leaves out 0.2.0 to 0.2.6.
    assert_eq!(old.fix.as_deref(), Some("0.2.0"));
    assert!(!found.found.iter().any(|f| f.version == "0.3.47"));
}

#[tokio::test]
#[ignore = "network"]
async fn searching_crates_io() {
    let dir = tempfile::tempdir().unwrap();
    let hits = CargoEcosystem.search(&net(dir.path()), Path::new("."), "serde_json", false).await.unwrap();
    assert_eq!(hits[0].name, "serde_json", "{hits:?}");
    assert!(hits[0].version.is_some() && hits[0].description.is_some() && hits[0].downloads.is_some());
}
