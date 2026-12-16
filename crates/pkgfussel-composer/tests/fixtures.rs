use pkgfussel_composer::ComposerEcosystem;
use pkgfussel_core::{Change, ConfigValue, Ecosystem, EcosystemKind, PackageManager, Section, Source, Step};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    dunce::canonicalize(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)).unwrap()
}

#[test]
fn detects_composer() {
    let root = fixture("composer");
    let info = ComposerEcosystem.detect(&root).unwrap().expect("a Composer project");
    assert_eq!(
        (info.kind, info.package_manager, info.has_workspaces),
        (EcosystemKind::Php, PackageManager::Composer, false)
    );
    assert!(ComposerEcosystem.detect(&fixture("npm")).unwrap().is_none());
    let workspaces = ComposerEcosystem.workspaces(&root).unwrap();
    let names: Vec<_> = workspaces.iter().map(|w| (w.path.as_str(), w.name.as_str())).collect();
    assert_eq!(names, [(".", "fixture/composer")]);
}

#[test]
fn packages_with_their_installed_versions() {
    let root = fixture("composer");
    let workspace = &ComposerEcosystem.workspaces(&root).unwrap()[0];
    let packages = ComposerEcosystem.packages(workspace).unwrap();
    let find = |name: &str| packages.iter().find(|p| p.name == name).expect(name);

    let monolog = find("monolog/monolog");
    assert_eq!((monolog.section, monolog.installed.as_deref()), (Section::Dependencies, Some("3.5.0")));
    assert_eq!(monolog.source, Source::Registry { name: "monolog/monolog".into(), range: "^3.0".into() });
    assert!(monolog.description.as_deref().is_some_and(|d| d.starts_with("Sends your logs")));
    // Package names are case insensitive.
    assert_eq!(find("Psr/Log").installed.as_deref(), Some("3.0.0"));
    for platform in ["php", "ext-json"] {
        assert_eq!((&find(platform).source, find(platform).installed.as_deref()), (&Source::Platform, None));
    }
    assert_eq!(find("acme/tools").source, Source::Git);
    assert_eq!(find("acme/local").source, Source::Local);
    let phpunit = find("phpunit/phpunit");
    assert_eq!((phpunit.section, phpunit.installed.as_deref()), (Section::DevDependencies, None));
}

fn runs(steps: &[Step]) -> Vec<String> {
    steps
        .iter()
        .map(|s| match s {
            Step::Run(c) => c.args.join(" "),
            other => panic!("not a command: {other:?}"),
        })
        .collect()
}

#[test]
fn updates_within_and_beyond_the_constraint() {
    let root = fixture("composer");
    let workspace = &ComposerEcosystem.workspaces(&root).unwrap()[0];
    let change = |name: &str, section, version: &str| Change { name: name.into(), section, version: version.into() };
    let steps = ComposerEcosystem
        .change_steps(
            &root,
            workspace,
            &[
                change("monolog/monolog", Section::Dependencies, "3.8.1"),
                change("Psr/Log", Section::Dependencies, "v3.0.2"),
                change("phpunit/phpunit", Section::DevDependencies, "11.0.0"),
            ],
        )
        .unwrap();
    assert_eq!(
        runs(&steps),
        [
            "require --no-interaction --no-progress phpunit/phpunit:^11.0 --dev --no-update",
            "update --no-interaction --no-progress monolog/monolog:3.8.1 Psr/Log:3.0.2 phpunit/phpunit:11.0.0 --with-dependencies",
        ]
    );
    assert!(steps.iter().all(|s| matches!(s, Step::Run(c) if c.program == "composer" && Path::new(&c.cwd) == root)));
    for (name, version) in [("php", "8.4.0"), ("acme/tools", "1.0.0"), ("nope/nope", "1.0.0")] {
        assert!(
            ComposerEcosystem.change_steps(&root, workspace, &[change(name, Section::Dependencies, version)]).is_err()
        );
    }
}

#[test]
fn constraints_adding_and_removing() {
    let root = fixture("composer");
    let workspace = &ComposerEcosystem.workspaces(&root).unwrap()[0];
    let range = ComposerEcosystem.range_steps(&root, workspace, "monolog/monolog", Section::Dependencies, "~3.5.0");
    assert_eq!(
        runs(&range.unwrap()),
        ["require --no-interaction --no-progress monolog/monolog:~3.5.0 --with-dependencies"]
    );
    let php = ComposerEcosystem.range_steps(&root, workspace, "php", Section::Dependencies, "^8.2");
    assert_eq!(runs(&php.unwrap()), ["require --no-interaction --no-progress php:^8.2 --with-dependencies"]);
    assert!(
        ComposerEcosystem.range_steps(&root, workspace, "monolog/monolog", Section::Dependencies, "dev-main").is_err()
    );

    let add = ComposerEcosystem.add_steps(&root, workspace, "guzzlehttp/guzzle", Section::DevDependencies, "^7.9");
    assert_eq!(
        runs(&add.unwrap()),
        ["require --no-interaction --no-progress guzzlehttp/guzzle:^7.9 --dev --with-dependencies"]
    );
    for name in ["guzzle", "a/b c", "/b"] {
        assert!(ComposerEcosystem.add_steps(&root, workspace, name, Section::Dependencies, "^1.0").is_err());
    }
    assert!(ComposerEcosystem.add_steps(&root, workspace, "a/b", Section::PeerDependencies, "^1.0").is_err());

    let names = ["monolog/monolog".to_owned(), "phpunit/phpunit".to_owned(), "psr/log".to_owned()];
    let remove = ComposerEcosystem.remove_steps(&root, workspace, &names).unwrap();
    assert_eq!(
        runs(&remove),
        [
            "remove --no-interaction --no-progress monolog/monolog psr/log",
            "remove --no-interaction --no-progress phpunit/phpunit --dev"
        ]
    );
    assert!(ComposerEcosystem.remove_steps(&root, workspace, &["nope/nope".to_owned()]).is_err());
}

#[test]
fn dependency_tree_from_what_is_installed() {
    let root = fixture("composer");
    let workspace = &ComposerEcosystem.workspaces(&root).unwrap()[0];
    let graph = ComposerEcosystem.dependencies(&root, workspace).unwrap();
    let node = |name: &str| graph.nodes.iter().position(|n| n.name == name).unwrap() as u32;
    let deps = |name: &str| {
        let mut deps: Vec<&str> =
            graph.nodes[node(name) as usize].deps.iter().map(|&d| graph.nodes[d as usize].name.as_str()).collect();
        deps.sort_unstable();
        deps
    };
    assert_eq!(deps("monolog/monolog"), ["psr/log"]);
    // A provided name leads to the package that provides it.
    assert_eq!(deps("acme/tools"), ["acme/local", "monolog/monolog"]);
    let roots: Vec<_> = graph.roots.iter().map(|r| (r.name.as_str(), r.section, r.node)).collect();
    assert_eq!(
        roots,
        [
            ("Psr/Log", Section::Dependencies, Some(node("psr/log"))),
            ("acme/local", Section::Dependencies, Some(node("acme/local"))),
            ("acme/tools", Section::Dependencies, Some(node("acme/tools"))),
            ("monolog/monolog", Section::Dependencies, Some(node("monolog/monolog"))),
            ("phpunit/phpunit", Section::DevDependencies, None),
        ]
    );
}

#[test]
fn sizes_of_the_vendor_folders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    let from = fixture("composer");
    std::fs::create_dir_all(root.join("vendor/composer")).unwrap();
    for file in ["composer.json", "vendor/composer/installed.json"] {
        std::fs::copy(from.join(file), root.join(file)).unwrap();
    }
    let write = |path: &str, bytes: usize| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![b'x'; bytes]).unwrap();
    };
    write("vendor/monolog/monolog/src/Logger.php", 40_000);
    write("vendor/psr/log/src/LoggerInterface.php", 8_000);
    write("vendor/acme/tools/Tool.php", 4_000);
    let workspace = &ComposerEcosystem.workspaces(&root).unwrap()[0];
    let report = ComposerEcosystem.sizes(&root, workspace, &|_, _| {}).unwrap();
    let find = |name: &str| report.packages.iter().find(|p| p.entry.name == name).unwrap();
    let monolog = find("monolog/monolog");
    assert!(monolog.entry.size >= 40_000 && monolog.installed > monolog.entry.size);
    assert!(find("acme/local").linked);
    assert!(find("phpunit/phpunit").missing);
    // psr/log comes in through monolog and directly: shared.
    assert!(report.shared.iter().any(|s| s.name == "psr/log") || find("Psr/Log").entry.size >= 8_000);
    assert_eq!(report.count, 4);
}

#[test]
fn config_section_and_logins() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    std::fs::copy(fixture("composer").join("composer.json"), root.join("composer.json")).unwrap();
    let original = std::fs::read_to_string(root.join("composer.json")).unwrap();
    let files = ComposerEcosystem.config_files(&root).unwrap();
    let names: Vec<_> = files.iter().map(|f| (f.name.as_str(), f.section.as_deref(), f.exists)).collect();
    assert_eq!(names, [("composer.json", Some("config"), false), ("auth.json", None, false)]);

    let key = |k: &str| vec![k.to_owned()];
    let text = |v: &str| ConfigValue::Text { value: v.into() };
    ComposerEcosystem.set_config_value(&root, "composer.json", &key("sort-packages"), Some(&text("true"))).unwrap();
    ComposerEcosystem.set_config_value(&root, "composer.json", &key("process-timeout"), Some(&text("600"))).unwrap();
    let written = std::fs::read_to_string(root.join("composer.json")).unwrap();
    // The rest of the file stays as it was written; the section comes last.
    let without = written.replace(
        ",\n    \"config\": {\n        \"sort-packages\": true,\n        \"process-timeout\": 600\n    }\n}",
        "\n}",
    );
    assert_eq!(without, original);
    let config = &ComposerEcosystem.config_files(&root).unwrap()[0];
    assert!(config.exists && config.content.starts_with("{\n    \"sort-packages\": true"));
    assert_eq!(config.entries.as_ref().unwrap().len(), 2);
    assert!(ComposerEcosystem.set_config_comment(&root, "composer.json", &key("sort-packages"), Some("x")).is_err());

    ComposerEcosystem.save_config_file(&root, "composer.json", Some("{ \"bin-dir\": \"bin\" }")).unwrap();
    assert!(ComposerEcosystem.config_files(&root).unwrap()[0].content.contains("\"bin-dir\": \"bin\""));
    assert!(ComposerEcosystem.save_config_file(&root, "composer.json", Some("[1]")).is_err());
    // Taking the section out leaves composer.json as it was.
    ComposerEcosystem.save_config_file(&root, "composer.json", None).unwrap();
    assert_eq!(std::fs::read_to_string(root.join("composer.json")).unwrap(), original);

    let login = ConfigValue::Complex { text: String::new() };
    assert!(ComposerEcosystem.set_config_value(&root, "auth.json", &key("github-oauth"), Some(&login)).is_err());
    ComposerEcosystem
        .save_config_file(&root, "auth.json", Some("{\n    \"github-oauth\": {\"github.com\": \"x\"}\n}\n"))
        .unwrap();
    let auth = &ComposerEcosystem.config_files(&root).unwrap()[1];
    assert!(auth.exists && auth.entries.as_ref().is_some_and(|e| e[0].key == key("github-oauth")));
    assert!(ComposerEcosystem.save_config_file(&root, "other.json", Some("{}")).is_err());
}
