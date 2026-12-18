use pkgfussel_core::{Ecosystem, PackageManager, Section, Source};
use pkgfussel_gradle::JavaEcosystem;
use std::path::Path;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    }
}

#[test]
fn build_with_catalog_platform_and_plugins() {
    let home = tempfile::tempdir().unwrap();
    let cached = home.path().join("caches/modules-2/files-2.1");
    write(
        &cached,
        &[
            ("com.google.guava/guava/33.3.1-jre/abc/guava-33.3.1-jre.jar", ""),
            ("org.slf4j/slf4j-api/2.0.17/abc/slf4j-api-2.0.17.jar", ""),
            ("org.slf4j/slf4j-api/2.0.18/abc/slf4j-api-2.0.18.jar", ""),
            (
                "org.demo/demo-bom/1.0/abc/demo-bom-1.0.pom",
                "<project><groupId>org.demo</groupId><artifactId>demo-bom</artifactId><version>1.0</version>\
                 <dependencyManagement><dependencies><dependency><groupId>org.demo</groupId><artifactId>lib</artifactId>\
                 <version>4.2</version></dependency></dependencies></dependencyManagement></project>",
            ),
        ],
    );
    // SAFETY of the test: the only test in this binary that reads the variable.
    unsafe { std::env::set_var("GRADLE_USER_HOME", home.path()) };

    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    write(
        &root,
        &[
            ("settings.gradle.kts", "rootProject.name = \"shop\"\ninclude(\":app\")\ninclude(\":libs:util\")\n"),
            (
                "gradle/libs.versions.toml",
                "[libraries]\nguava = \"com.google.guava:guava:33.3.1-jre\"\n[plugins]\nboot = \"org.springframework.boot:3.5.0\"\n",
            ),
            (
                "gradle/wrapper/gradle-wrapper.properties",
                "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.14.3-all.zip\n",
            ),
            ("gradle.properties", "slf4jVersion=2.0.+\n"),
            ("build.gradle.kts", "plugins {\n    alias(libs.plugins.boot) apply false\n}\n"),
            (
                "app/build.gradle.kts",
                "plugins {\n    alias(libs.plugins.boot)\n    id(\"com.diffplug.spotless\") version \"7.0.0\"\n}\n\
                 dependencies {\n    implementation(project(\":libs:util\"))\n    api(libs.guava)\n\
                 implementation(platform(\"org.demo:demo-bom:1.0\"))\n    implementation(\"org.demo:lib\")\n\
                 implementation(\"org.slf4j:slf4j-api:$slf4jVersion\")\n    testImplementation(\"junit:junit:4.13.2\")\n}\n",
            ),
            ("libs/util/build.gradle", "dependencies {\n    compileOnly 'org.projectlombok:lombok:1.18.36'\n}\n"),
        ],
    );

    let info = JavaEcosystem.detect(&root).unwrap().unwrap();
    assert_eq!(
        (info.package_manager, info.package_manager_version.as_deref(), info.has_workspaces),
        (PackageManager::Gradle, Some("8.14.3"), true)
    );
    let workspaces = JavaEcosystem.workspaces(&root).unwrap();
    let names: Vec<(&str, &str)> = workspaces.iter().map(|w| (w.name.as_str(), w.path.as_str())).collect();
    assert_eq!(names, [("shop", "."), ("app", "app"), ("util", "libs/util")]);

    let app = JavaEcosystem.packages(&workspaces[1]).unwrap();
    let row = |name: &str| {
        app.iter().find(|p| p.name == name).map(|p| (p.section, p.declared.as_str(), p.installed.as_deref(), &p.source))
    };
    assert_eq!(row("util"), Some((Section::Dependencies, "", None, &Source::Workspace)));
    assert_eq!(
        row("com.google.guava:guava"),
        Some((
            Section::Dependencies,
            "33.3.1-jre",
            Some("33.3.1-jre"),
            &Source::Catalog { catalog: "libs.versions.toml".into() }
        ))
    );
    assert_eq!(
        row("org.demo:lib").map(|r| (r.1, r.3.clone())),
        Some(("4.2", Source::Catalog { catalog: "org.demo:demo-bom".into() }))
    );
    assert_eq!(row("org.slf4j:slf4j-api").map(|r| (r.1, r.2)), Some(("2.0.+", Some("2.0.18"))));
    assert_eq!(row("junit:junit").map(|r| r.0), Some(Section::DevDependencies));
    // Spring Boot is declared at the root; the module's own plugin is listed with it.
    assert!(row("org.springframework.boot").is_none());
    assert_eq!(
        row("com.diffplug.spotless").map(|r| (r.0, r.3.clone())),
        Some((
            Section::BuildDependencies,
            Source::Registry {
                name: "com.diffplug.spotless:com.diffplug.spotless.gradle.plugin".into(),
                range: "7.0.0".into()
            }
        ))
    );
    let root_packages = JavaEcosystem.packages(&workspaces[0]).unwrap();
    assert_eq!(root_packages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["org.springframework.boot"]);

    let util = JavaEcosystem.packages(&workspaces[2]).unwrap();
    assert_eq!(util[0].section, Section::PeerDependencies);
    assert_eq!(JavaEcosystem.config_files(&root).unwrap()[0].name, "gradle.properties");
}

#[test]
fn a_pom_makes_it_maven() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("pom.xml", "<project><artifactId>x</artifactId></project>"), ("build.gradle", "")]);
    assert_eq!(JavaEcosystem.detect(dir.path()).unwrap().unwrap().package_manager, PackageManager::Maven);
}

#[test]
fn kotlin_builds() {
    use pkgfussel_core::EcosystemKind;
    let kind = |files: &[(&str, &str)]| {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), files);
        JavaEcosystem.detect(dir.path()).unwrap().unwrap().kind
    };
    assert_eq!(kind(&[("build.gradle.kts", "plugins {\n    java\n}\n")]), EcosystemKind::Java);
    assert_eq!(kind(&[("build.gradle.kts", "plugins {\n    kotlin(\"jvm\") version \"2.2.0\"\n}\n")]), EcosystemKind::Kotlin);
    assert_eq!(
        kind(&[
            ("settings.gradle.kts", "include(\":shared\")\n"),
            ("build.gradle.kts", "plugins {\n    alias(libs.plugins.kmp) apply false\n}\n"),
            ("shared/build.gradle.kts", "plugins {\n    alias(libs.plugins.kmp)\n}\n"),
            ("gradle/libs.versions.toml", "[plugins]\nkmp = { id = \"org.jetbrains.kotlin.multiplatform\", version = \"2.2.0\" }\n"),
        ]),
        EcosystemKind::Kotlin
    );
    assert_eq!(kind(&[("pom.xml", "<project><artifactId>a</artifactId></project>")]), EcosystemKind::Java);
    assert_eq!(
        kind(&[("pom.xml", "<project><artifactId>a</artifactId><build><plugins><plugin><artifactId>kotlin-maven-plugin</artifactId></plugin></plugins></build></project>")]),
        EcosystemKind::Kotlin
    );
}
