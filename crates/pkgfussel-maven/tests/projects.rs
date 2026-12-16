use pkgfussel_core::{Ecosystem, EcosystemKind, Section, Source};
use pkgfussel_maven::MavenEcosystem;

const PARENT: &str = r#"<project xmlns="http://maven.apache.org/POM/4.0.0">
  <groupId>org.demo</groupId><artifactId>shop</artifactId><version>1.0.0</version><packaging>pom</packaging>
  <modules><module>core</module><module>web</module></modules>
  <properties><junit.version>5.10.2</junit.version></properties>
  <dependencyManagement><dependencies>
    <dependency><groupId>org.junit.jupiter</groupId><artifactId>junit-jupiter</artifactId><version>${junit.version}</version><scope>test</scope></dependency>
  </dependencies></dependencyManagement>
</project>"#;

const WEB: &str = r#"<project>
  <parent><groupId>org.demo</groupId><artifactId>shop</artifactId><version>1.0.0</version></parent>
  <artifactId>web</artifactId>
  <dependencies>
    <dependency><groupId>${project.groupId}</groupId><artifactId>core</artifactId><version>${project.version}</version></dependency>
    <dependency><groupId>jakarta.servlet</groupId><artifactId>jakarta.servlet-api</artifactId><version>6.0.0</version><scope>provided</scope></dependency>
    <dependency><groupId>org.slf4j</groupId><artifactId>slf4j-api</artifactId><version>[2.0,3.0)</version><optional>true</optional></dependency>
    <dependency><groupId>org.junit.jupiter</groupId><artifactId>junit-jupiter</artifactId></dependency>
  </dependencies>
</project>"#;

#[test]
fn modules_and_dependencies() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    for (path, text) in [
        ("pom.xml", PARENT),
        ("web/pom.xml", WEB),
        ("core/pom.xml", "<project><groupId>org.demo</groupId><artifactId>core</artifactId></project>"),
    ] {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    }
    let info = MavenEcosystem.detect(&root).unwrap().unwrap();
    assert_eq!((info.kind, info.has_workspaces), (EcosystemKind::Java, true));
    let workspaces = MavenEcosystem.workspaces(&root).unwrap();
    let names: Vec<_> = workspaces.iter().map(|w| (w.name.as_str(), w.path.as_str())).collect();
    assert_eq!(names, [("shop", "."), ("core", "core"), ("web", "web")]);

    let packages = MavenEcosystem.packages(&workspaces[2]).unwrap();
    let found: Vec<_> = packages.iter().map(|p| (p.name.as_str(), p.section, p.declared.as_str())).collect();
    assert_eq!(
        found,
        [
            ("org.demo:core", Section::Dependencies, "1.0.0"),
            ("jakarta.servlet:jakarta.servlet-api", Section::PeerDependencies, "6.0.0"),
            ("org.slf4j:slf4j-api", Section::OptionalDependencies, "[2.0,3.0)"),
            ("org.junit.jupiter:junit-jupiter", Section::DevDependencies, "5.10.2"),
        ]
    );
    assert_eq!(packages[0].source, Source::Workspace);
    assert_eq!(packages[3].source, Source::Catalog { catalog: "org.demo:shop".into() });
}

/// Writes the files of `steps`; Maven itself is left out.
fn write(steps: Vec<pkgfussel_core::Step>) -> Vec<String> {
    steps
        .into_iter()
        .filter_map(|s| match s {
            pkgfussel_core::Step::WriteFile { file, content, summary } => {
                std::fs::write(&file, content).unwrap();
                Some(summary)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn change_add_and_remove() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    for (path, text) in [
        ("pom.xml", PARENT),
        ("web/pom.xml", WEB),
        ("core/pom.xml", "<project><groupId>org.demo</groupId><artifactId>core</artifactId></project>"),
    ] {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    }
    let web = &MavenEcosystem.workspaces(&root).unwrap()[2];
    let declared = |name: &str| {
        MavenEcosystem.packages(web).unwrap().into_iter().find(|p| p.name == name).map(|p| (p.section, p.declared))
    };
    let change = |name: &str, version: &str| pkgfussel_core::Change {
        name: name.into(),
        section: Section::Dependencies,
        version: version.into(),
    };

    // Its own version, and the managed one through the parent's property, in one go.
    let done = write(
        MavenEcosystem
            .change_steps(
                &root,
                web,
                &[
                    change("jakarta.servlet:jakarta.servlet-api", "6.1.0"),
                    change("org.junit.jupiter:junit-jupiter", "5.11.0"),
                ],
            )
            .unwrap(),
    );
    assert_eq!(done.len(), 2, "{done:?}");
    assert_eq!(declared("jakarta.servlet:jakarta.servlet-api").unwrap().1, "6.1.0");
    assert_eq!(declared("org.junit.jupiter:junit-jupiter").unwrap().1, "5.11.0");
    assert!(std::fs::read_to_string(root.join("pom.xml")).unwrap().contains("<junit.version>5.11.0</junit.version>"));

    write(
        MavenEcosystem.range_steps(&root, web, "org.slf4j:slf4j-api", Section::OptionalDependencies, "[2.0,)").unwrap(),
    );
    assert_eq!(declared("org.slf4j:slf4j-api").unwrap().1, "[2.0,)");
    assert!(
        MavenEcosystem.range_steps(&root, web, "org.slf4j:slf4j-api", Section::OptionalDependencies, "^2").is_err()
    );

    write(
        MavenEcosystem.add_steps(&root, web, "org.assertj:assertj-core", Section::DevDependencies, "3.26.0").unwrap(),
    );
    assert_eq!(declared("org.assertj:assertj-core"), Some((Section::DevDependencies, "3.26.0".into())));

    write(
        MavenEcosystem
            .remove_steps(&root, web, &["org.assertj:assertj-core".into(), "org.slf4j:slf4j-api".into()])
            .unwrap(),
    );
    assert_eq!((declared("org.assertj:assertj-core"), declared("org.slf4j:slf4j-api")), (None, None));
    assert!(MavenEcosystem.remove_steps(&root, web, &["no:such".into()]).is_err());
}
