//! Runs the real Cargo on a small project in a temp folder; needs cargo and the network.
//! Run with `cargo test -p pkgfussel-cargo --test cargo -- --ignored`.

use pkgfussel_cargo::CargoEcosystem;
use pkgfussel_core::{Change, Ecosystem, Section, Step, Workspace, toml_file};
use std::path::Path;

fn run(steps: Vec<Step>) {
    for step in steps {
        match step {
            Step::Run(command) => {
                let status = std::process::Command::new(&command.program)
                    .args(&command.args)
                    .current_dir(&command.cwd)
                    .status()
                    .unwrap();
                assert!(status.success(), "{} failed", command.display());
            }
            Step::SetToml { file, keys, value } => {
                toml_file::set_string_in_file(Path::new(&file), &keys, &value).unwrap()
            }
            Step::SetJson { .. } | Step::WriteFile { .. } => unreachable!("Cargo writes TOML only"),
        }
    }
}

fn installed(ws: &Workspace, name: &str, section: Section) -> (String, Option<String>) {
    let p = CargoEcosystem.packages(ws).unwrap().into_iter().find(|p| p.name == name && p.section == section).unwrap();
    (p.declared, p.installed)
}

#[test]
#[ignore = "runs cargo and needs the network"]
fn update_change_range_and_remove() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "").unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nitoa = \"1.0.1\" # numbers\n\n[dev-dependencies]\nryu = { version = \"=1.0.10\" }\n",
    )
    .unwrap();
    run(vec![Step::Run(pkgfussel_core::Command::new("cargo", &root).arg("generate-lockfile"))]);
    let ws = CargoEcosystem.workspaces(&root).unwrap().remove(0);

    let change = |name: &str, section, version: &str| Change { name: name.into(), section, version: version.into() };
    run(CargoEcosystem.change_steps(&root, &ws, &[change("itoa", Section::Dependencies, "1.0.5")]).unwrap());
    assert_eq!(installed(&ws, "itoa", Section::Dependencies), ("1.0.1".into(), Some("1.0.5".into())));

    run(CargoEcosystem.change_steps(&root, &ws, &[change("ryu", Section::DevDependencies, "1.0.15")]).unwrap());
    assert_eq!(installed(&ws, "ryu", Section::DevDependencies), ("=1.0.15".into(), Some("1.0.15".into())));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("itoa = \"1.0.1\" # numbers"), "{manifest}");

    run(CargoEcosystem.range_steps(&root, &ws, "itoa", Section::Dependencies, "~1.0.3").unwrap());
    let (declared, version) = installed(&ws, "itoa", Section::Dependencies);
    assert_eq!(declared, "~1.0.3");
    assert!(version.unwrap().starts_with("1.0."));

    run(CargoEcosystem.remove_steps(&root, &ws, &["ryu".into()]).unwrap());
    assert!(CargoEcosystem.packages(&ws).unwrap().iter().all(|p| p.name != "ryu"));
}

#[test]
#[ignore = "runs cargo and needs the network"]
fn adding_crates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "").unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
        .unwrap();
    let ws = CargoEcosystem.workspaces(&root).unwrap().remove(0);

    run(CargoEcosystem.add_steps(&root, &ws, "itoa", Section::Dependencies, "1.0.5").unwrap());
    run(CargoEcosystem.add_steps(&root, &ws, "ryu", Section::DevDependencies, "=1.0.10").unwrap());
    run(CargoEcosystem.add_steps(&root, &ws, "cc", Section::BuildDependencies, "~1.2.0").unwrap());
    run(CargoEcosystem.add_steps(&root, &ws, "log", Section::OptionalDependencies, "0.4").unwrap());
    assert_eq!(installed(&ws, "itoa", Section::Dependencies).0, "1.0.5");
    assert_eq!(installed(&ws, "ryu", Section::DevDependencies), ("=1.0.10".into(), Some("1.0.10".into())));
    assert_eq!(installed(&ws, "cc", Section::BuildDependencies).0, "~1.2.0");
    assert_eq!(installed(&ws, "log", Section::OptionalDependencies).0, "0.4");
    assert!(CargoEcosystem.add_steps(&root, &ws, "bad name", Section::Dependencies, "1").is_err());
    assert!(CargoEcosystem.add_steps(&root, &ws, "x", Section::PeerDependencies, "1").is_err());
}
