use pkgfussel_core::{Ecosystem, Net, Package, Section, Source, UpdateKind};
use pkgfussel_maven::MavenEcosystem;
use std::path::Path;
use std::time::Duration;

fn net(cache: &Path) -> Net {
    Net::new(Net::client().unwrap(), cache.to_owned(), Duration::from_secs(3600), None)
}

#[tokio::test]
#[ignore = "network"]
async fn central_versions_details_and_search() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("pom.xml"), "<project><artifactId>demo</artifactId></project>").unwrap();
    let guava = Package {
        name: "com.google.guava:guava".into(),
        section: Section::Dependencies,
        declared: "31.0-jre".into(),
        source: Source::Registry { name: "com.google.guava:guava".into(), range: "31.0-jre".into() },
        installed: Some("31.0-jre".into()),
        description: None,
        platforms: Vec::new(),
    };
    let report = MavenEcosystem.updates(&net, root.path(), &[guava], false).await.unwrap();
    let s = &report.packages[0];
    assert_eq!((s.update, &s.error), (UpdateKind::Major, &None), "{s:?}");
    assert!(s.latest.as_deref().is_some_and(|v| !v.contains("rc")));

    let details = MavenEcosystem.details(&net, root.path(), "com.google.guava:guava", false).await.unwrap();
    assert!(details.versions.len() > 50 && details.license.is_some(), "{details:?}");
    assert!(details.repository.as_deref().is_some_and(|r| r.contains("github.com/google/guava")));

    let hits = MavenEcosystem.search(&net, root.path(), "com.google.guava:guava", false).await.unwrap();
    assert_eq!(hits.first().map(|h| h.name.as_str()), Some("com.google.guava:guava"));
}

#[tokio::test]
#[ignore = "downloads the advisory database"]
async fn advisories_of_an_old_guava() {
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("pom.xml"), "<project><artifactId>demo</artifactId></project>").unwrap();
    let packages = [
        ("com.google.guava:guava".to_owned(), vec!["30.1.1-android".to_owned()]),
        ("org.apache.commons:commons-lang3".to_owned(), vec!["3.18.0".to_owned()]),
    ];
    let found = MavenEcosystem.advisories(&net, root.path(), &packages, false).await;
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    assert_eq!(found.found.len(), 1, "{:?}", found.found);
    let guava = &found.found[0];
    assert!(guava.advisories.len() >= 2);
    // The fix stays on the android line.
    let fix = guava.fix.as_deref().unwrap();
    assert!(fix.ends_with("-android"), "{fix}");
    assert!(guava.advisories.iter().all(|a| a.fixed.as_deref().is_some_and(|f| f.ends_with("-android"))));
}
