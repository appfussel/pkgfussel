use pkgfussel_cargo::CargoEcosystem;
use pkgfussel_core::{Change, Ecosystem, EcosystemKind, ErrorKind, PackageManager, Section, Source, Step};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    dunce::canonicalize(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)).unwrap()
}

#[test]
fn detects_cargo_and_its_workspace() {
    let root = fixture("cargo-workspace");
    let info = CargoEcosystem.detect(&root).unwrap().expect("a Cargo project");
    assert_eq!(
        (info.kind, info.package_manager, info.has_workspaces),
        (EcosystemKind::Rust, PackageManager::Cargo, true)
    );
    assert!(CargoEcosystem.detect(&fixture("npm")).unwrap().is_none());

    let workspaces = CargoEcosystem.workspaces(&root).unwrap();
    let names: Vec<_> = workspaces.iter().map(|w| (w.path.as_str(), w.name.as_str())).collect();
    // The excluded folder is left out.
    assert_eq!(names, [(".", "cargo-workspace (workspace)"), ("crates/app", "app"), ("crates/util", "util")]);
}

#[test]
fn crates_with_their_locked_versions() {
    let root = fixture("cargo-workspace");
    let workspaces = CargoEcosystem.workspaces(&root).unwrap();
    let app = CargoEcosystem.packages(&workspaces[1]).unwrap();
    let find = |name: &str, section| app.iter().find(|p| p.name == name && p.section == section).expect(name);

    let serde = find("serde", Section::Dependencies);
    assert_eq!((serde.declared.as_str(), serde.installed.as_deref()), ("1", Some("1.0.219")));
    assert_eq!(serde.source, Source::Registry { name: "serde".into(), range: "1".into() });
    // Two versions of one crate: each section gets the one its requirement allows.
    assert_eq!(find("rand", Section::Dependencies).installed.as_deref(), Some("0.8.5"));
    assert_eq!(find("rand", Section::DevDependencies).installed.as_deref(), Some("0.9.1"));
    assert_eq!(find("log", Section::OptionalDependencies).installed.as_deref(), Some("0.4.27"));
    assert_eq!(find("cc", Section::BuildDependencies).installed.as_deref(), Some("1.2.27"));
    let fancy = find("fancy", Section::Dependencies);
    assert_eq!((fancy.source.clone(), fancy.declared.as_str()), (Source::Git, "https://github.com/example/fancy#v1"));
    let util = find("util", Section::Dependencies);
    assert_eq!((util.source.clone(), util.description.as_deref()), (Source::Workspace, Some("Small helpers")));
    assert_eq!(util.installed.as_deref(), Some("0.2.0"));

    // The virtual root lists what its members can inherit.
    let shared = CargoEcosystem.packages(&workspaces[0]).unwrap();
    let names: Vec<_> = shared.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["serde", "util"]);
    assert_eq!(shared[0].installed.as_deref(), Some("1.0.219"));
}

#[test]
fn a_member_opened_alone_inherits_from_its_workspace() {
    let member = fixture("cargo-workspace/crates/app");
    let workspaces = CargoEcosystem.workspaces(&member).unwrap();
    assert_eq!(workspaces.len(), 1);
    let packages = CargoEcosystem.packages(&workspaces[0]).unwrap();
    let serde = packages.iter().find(|p| p.name == "serde").unwrap();
    assert_eq!((serde.declared.as_str(), serde.installed.as_deref()), ("1", Some("1.0.219")));
}

#[test]
fn config_files_in_their_folders() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n").unwrap();
    let files = CargoEcosystem.config_files(dir.path()).unwrap();
    let names: Vec<_> = files.iter().map(|f| (f.name.as_str(), f.exists)).collect();
    assert_eq!(names, [(".cargo/config.toml", false), ("rust-toolchain.toml", false)]);

    // The folder is made on the first setting.
    let value = pkgfussel_core::ConfigValue::Text { value: "true".into() };
    CargoEcosystem
        .set_config_value(dir.path(), ".cargo/config.toml", &["net".into(), "offline".into()], Some(&value))
        .unwrap();
    let text = std::fs::read_to_string(dir.path().join(".cargo/config.toml")).unwrap();
    assert!(text.contains("[net]") && text.contains("offline = true"), "{text}");
    assert!(CargoEcosystem.save_config_file(dir.path(), "Cargo.toml", Some("")).is_err());
    CargoEcosystem.save_config_file(dir.path(), ".cargo/config.toml", None).unwrap();
    assert!(!dir.path().join(".cargo/config.toml").exists());
}

fn shown(steps: &[Step]) -> Vec<String> {
    steps.iter().map(Step::display).collect()
}

fn change(name: &str, section: Section, version: &str) -> Change {
    Change { name: name.into(), section, version: version.into() }
}

#[test]
fn updates_set_the_lockfile_and_move_requirements_that_do_not_allow_them() {
    let root = fixture("cargo-workspace");
    let workspaces = CargoEcosystem.workspaces(&root).unwrap();
    let app = &workspaces[1];
    let manifest = |dir: &str| root.join(dir).join("Cargo.toml").display().to_string();

    // Allowed by `0.8`: only the lockfile moves, and only the version the dependencies use.
    let steps = CargoEcosystem.change_steps(&root, app, &[change("rand", Section::Dependencies, "0.8.6")]).unwrap();
    assert_eq!(shown(&steps), ["cargo update --package rand@0.8.5 --precise 0.8.6"]);
    assert!(steps.iter().all(|s| matches!(s, Step::Run(c) if Path::new(&c.cwd) == root)));

    let steps = CargoEcosystem.change_steps(&root, app, &[change("rand", Section::DevDependencies, "0.10.0")]).unwrap();
    assert_eq!(
        shown(&steps),
        [
            format!("set dev-dependencies.rand to 0.10 in {}", manifest("crates/app")),
            "cargo update --package rand@0.9.1 --precise 0.10.0".into()
        ]
    );
    // An inherited one changes in the workspace root.
    let steps = CargoEcosystem.change_steps(&root, app, &[change("serde", Section::Dependencies, "2.0.0")]).unwrap();
    assert_eq!(
        shown(&steps)[0],
        format!("set workspace.dependencies.serde.version to 2 in {}", root.join("Cargo.toml").display())
    );

    let steps = CargoEcosystem.range_steps(&root, app, "cc", Section::BuildDependencies, "~1.2.20").unwrap();
    assert_eq!(
        shown(&steps),
        [
            format!("set build-dependencies.cc to ~1.2.20 in {}", manifest("crates/app")),
            "cargo update --package cc@1.2.27".into()
        ]
    );
    assert!(CargoEcosystem.range_steps(&root, app, "cc", Section::BuildDependencies, "one").is_err());

    let git = CargoEcosystem.change_steps(&root, app, &[change("fancy", Section::Dependencies, "2.0.0")]);
    assert_eq!(git.unwrap_err().kind, ErrorKind::Invalid);
    let missing = CargoEcosystem.change_steps(&root, app, &[change("nope", Section::Dependencies, "1.0.0")]);
    assert_eq!(missing.unwrap_err().kind, ErrorKind::NotFound);
}

#[test]
fn removing_goes_section_by_section() {
    let root = fixture("cargo-workspace");
    let workspaces = CargoEcosystem.workspaces(&root).unwrap();
    let steps =
        CargoEcosystem.remove_steps(&root, &workspaces[1], &["rand".into(), "cc".into(), "log".into()]).unwrap();
    assert_eq!(shown(&steps), ["cargo remove rand log", "cargo remove rand --dev", "cargo remove cc --build"]);
    assert!(steps.iter().all(|s| matches!(s, Step::Run(c) if Path::new(&c.cwd) == root.join("crates/app"))));
    assert!(CargoEcosystem.remove_steps(&root, &workspaces[0], &["serde".into()]).is_err());
}

#[test]
fn dependency_tree_from_the_lockfile() {
    let root = fixture("cargo-workspace");
    let workspaces = CargoEcosystem.workspaces(&root).unwrap();
    let graph = CargoEcosystem.dependencies(&root, &workspaces[1]).unwrap();
    let version = |node: Option<u32>| node.and_then(|i| graph.nodes[i as usize].version.clone());
    let roots: Vec<_> =
        graph.roots.iter().map(|r| (r.name.as_str(), r.section, version(r.node).unwrap_or_default())).collect();
    assert!(roots.contains(&("rand", Section::Dependencies, "0.8.5".into())), "{roots:?}");
    assert!(roots.contains(&("rand", Section::DevDependencies, "0.9.1".into())), "{roots:?}");
    assert!(roots.contains(&("fancy", Section::Dependencies, "1.0.0".into())), "{roots:?}");

    // util and the workspace both use the one serde.
    let node = |name: &str| graph.roots.iter().find(|r| r.name == name).and_then(|r| r.node).unwrap();
    let util = &graph.nodes[node("util") as usize];
    assert_eq!(util.deps, [node("serde")]);
    assert_eq!(graph.nodes.iter().filter(|n| n.name == "serde").count(), 1);
}
