//! Runs the real Composer on a small project in a temp folder; needs composer and the network.
//! Run with `cargo test -p pkgfussel-composer --test composer -- --ignored`.

use pkgfussel_composer::ComposerEcosystem;
use pkgfussel_core::{Change, Command, Ecosystem, Section, Step, Workspace};

fn run(steps: Vec<Step>) {
    for step in steps {
        let Step::Run(command) = step else { unreachable!("Composer only runs commands") };
        let status = std::process::Command::new(&command.program)
            .args(&command.args)
            .current_dir(&command.cwd)
            .status()
            .unwrap();
        assert!(status.success(), "{} failed", command.display());
    }
}

fn find(ws: &Workspace, name: &str) -> Option<(Section, String, Option<String>)> {
    let packages = ComposerEcosystem.packages(ws).unwrap();
    packages.into_iter().find(|p| p.name == name).map(|p| (p.section, p.declared, p.installed))
}

#[test]
#[ignore = "runs composer and needs the network"]
fn update_change_range_add_and_remove() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    std::fs::write(
        root.join("composer.json"),
        r#"{
    "name": "demo/demo",
    "require": {
        "php": ">=8.1",
        "psr/log": "^1.1"
    },
    "require-dev": {
        "psr/container": "1.1.1"
    }
}
"#,
    )
    .unwrap();
    run(vec![Step::Run(Command::new("composer", &root).args(["--no-interaction", "update"]))]);
    let ws = ComposerEcosystem.workspaces(&root).unwrap().remove(0);
    let (section, declared, installed) = find(&ws, "psr/log").unwrap();
    assert_eq!((section, declared.as_str()), (Section::Dependencies, "^1.1"));
    assert!(installed.is_some_and(|v| v.starts_with("1.1.")));
    // What Composer wrote into vendor reads as a tree and measures.
    let graph = ComposerEcosystem.dependencies(&root, &ws).unwrap();
    assert!(graph.roots.iter().all(|r| r.node.is_some()));
    let sizes = ComposerEcosystem.sizes(&root, &ws, &|_, _| {}).unwrap();
    assert!(sizes.packages.iter().all(|p| !p.missing && p.entry.size > 0), "{:?}", sizes.packages);

    let change = |name: &str, section, version: &str| Change { name: name.into(), section, version: version.into() };
    // Within the constraint: only the version moves.
    run(ComposerEcosystem.change_steps(&root, &ws, &[change("psr/log", Section::Dependencies, "1.1.0")]).unwrap());
    assert_eq!(find(&ws, "psr/log").unwrap().1, "^1.1");
    assert_eq!(find(&ws, "psr/log").unwrap().2.as_deref(), Some("1.1.0"));
    // Beyond it: the constraint moves along, in its form, and the version is the one picked.
    let changes =
        [change("psr/log", Section::Dependencies, "3.0.0"), change("psr/container", Section::DevDependencies, "2.0.1")];
    run(ComposerEcosystem.change_steps(&root, &ws, &changes).unwrap());
    assert_eq!(find(&ws, "psr/log"), Some((Section::Dependencies, "^3.0".into(), Some("3.0.0".into()))));
    assert_eq!(find(&ws, "psr/container"), Some((Section::DevDependencies, "2.0.1".into(), Some("2.0.1".into()))));

    run(ComposerEcosystem.range_steps(&root, &ws, "psr/log", Section::Dependencies, "~3.0.1").unwrap());
    let (_, declared, installed) = find(&ws, "psr/log").unwrap();
    assert_eq!(declared, "~3.0.1");
    assert!(installed.is_some_and(|v| v != "3.0.0" && v.starts_with("3.0.")));

    run(ComposerEcosystem.add_steps(&root, &ws, "psr/clock", Section::DevDependencies, "^1.0").unwrap());
    let (section, declared, installed) = find(&ws, "psr/clock").unwrap();
    assert_eq!((section, declared.as_str()), (Section::DevDependencies, "^1.0"));
    assert!(installed.is_some());

    run(ComposerEcosystem.remove_steps(&root, &ws, &["psr/clock".into(), "psr/container".into()]).unwrap());
    assert!(find(&ws, "psr/clock").is_none() && find(&ws, "psr/container").is_none());
    assert!(!root.join("vendor/psr/clock").exists());
}
