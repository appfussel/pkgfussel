use pkgfussel_core::{Ecosystem, Net, Package, Section, Source};
use pkgfussel_gradle::GradleEcosystem;
use std::time::Duration;

#[tokio::test]
#[ignore = "network"]
async fn libraries_and_plugins_from_their_repositories() {
    let cache = tempfile::tempdir().unwrap();
    let net = Net::new(Net::client().unwrap(), cache.path().to_owned(), Duration::from_secs(3600), None);
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("settings.gradle.kts"),
        "dependencyResolutionManagement { repositories { mavenCentral() } }",
    )
    .unwrap();
    let package = |name: &str, registry: &str, declared: &str, section| Package {
        name: name.into(),
        section,
        declared: declared.into(),
        source: Source::Registry { name: registry.into(), range: declared.into() },
        installed: None,
        description: None,
        platforms: Vec::new(),
    };
    let packages = [
        package("org.slf4j:slf4j-api", "org.slf4j:slf4j-api", "1.7.+", Section::Dependencies),
        package(
            "org.jetbrains.kotlin.jvm",
            "org.jetbrains.kotlin.jvm:org.jetbrains.kotlin.jvm.gradle.plugin",
            "2.0.0",
            Section::BuildDependencies,
        ),
    ];
    let report = GradleEcosystem.updates(&net, root.path(), &packages, false).await.unwrap();
    let slf4j = &report.packages[0];
    assert_eq!(slf4j.name, "org.slf4j:slf4j-api");
    assert!(slf4j.wanted.as_deref().is_some_and(|w| w.starts_with("1.7.")), "{slf4j:?}");
    let kotlin = &report.packages[1];
    assert_eq!(kotlin.name, "org.jetbrains.kotlin.jvm");
    assert!(kotlin.latest.is_some() && kotlin.error.is_none(), "{kotlin:?}");
}
