//! Runs the real package managers on copies of the fixtures; needs npm, pnpm, bun and corepack
//! (for yarn 1) and the network. Run with `cargo test -p pkgfussel-node --test package_managers -- --ignored`.

use pkgfussel_core::{Change, Command, Ecosystem, Section, Step, Workspace, json_edit};
use pkgfussel_node::NodeEcosystem;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tempfile::TempDir;

fn copy_of(name: &str) -> TempDir {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name), dir.path());
    dir
}

/// A folder with a `yarn` from corepack, put in front of PATH.
fn path() -> &'static str {
    static PATH: OnceLock<(TempDir, String)> = OnceLock::new();
    &PATH
        .get_or_init(|| {
            let shims = tempfile::tempdir().unwrap();
            let ok = std::process::Command::new("corepack")
                .args(["enable", "--install-directory"])
                .arg(shims.path())
                .arg("yarn")
                .status()
                .is_ok_and(|s| s.success());
            assert!(ok, "corepack enable");
            let path = format!("{}:{}", shims.path().display(), std::env::var("PATH").unwrap_or_default());
            (shims, path)
        })
        .1
}

fn run(command: &Command) {
    println!("$ {}  (in {})", command.display(), command.cwd);
    let output = std::process::Command::new(&command.program)
        .args(&command.args)
        .current_dir(&command.cwd)
        .env("PATH", path())
        .env("COREPACK_ENABLE_DOWNLOAD_PROMPT", "0")
        .env("npm_config_confirm_modules_purge", "false")
        .env("npm_config_manage_package_manager_versions", "false")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "{} failed:\n{text}", command.display());
}

fn workspace(root: &Path, path: &str) -> Workspace {
    NodeEcosystem.workspaces(root).unwrap().into_iter().find(|w| w.path == path).expect("workspace")
}

fn manifest(dir: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(Path::new(dir).join("package.json")).unwrap()).unwrap()
}

fn installed(ws: &Workspace, name: &str) -> Option<String> {
    NodeEcosystem.packages(ws).unwrap().into_iter().find(|p| p.name == name).and_then(|p| p.installed)
}

/// Sets `name` to `version` in `path` and checks manifest and install, then removes it.
fn run_steps(steps: Vec<Step>) {
    for step in steps {
        match step {
            Step::Run(command) => run(&command),
            Step::SetJson { file, keys, value } => {
                json_edit::set_string_in_file(Path::new(&file), &keys, &value).unwrap()
            }
            Step::SetToml { .. } | Step::WriteFile { .. } => unreachable!("Node writes JSON only"),
        }
    }
}

/// Writes `range` for `name` in `path`; the installed version must follow it.
fn set_range(fixture: &str, path: &str, name: &str, range: &str, expected: &str) {
    let dir = copy_of(fixture);
    let root: PathBuf = dunce::canonicalize(dir.path()).unwrap();
    let ws = workspace(&root, path);
    let pm = NodeEcosystem.detect(&root).unwrap().unwrap().package_manager.command();
    run(&Command::new(pm, &root).arg("install"));
    run_steps(NodeEcosystem.range_steps(&root, &ws, name, Section::Dependencies, range).unwrap());
    assert_eq!(manifest(&ws.dir)["dependencies"][name], range, "{fixture}: saved range");
    assert_eq!(installed(&ws, name).as_deref(), Some(expected), "{fixture}: installed");
}

fn update_then_remove(fixture: &str, path: &str, name: &str, section: Section, version: &str, saved: &str) {
    let dir = copy_of(fixture);
    let root: PathBuf = dunce::canonicalize(dir.path()).unwrap();
    let ws = workspace(&root, path);
    // Like a real project: installed with its own package manager first.
    let pm = NodeEcosystem.detect(&root).unwrap().unwrap().package_manager.command();
    run(&Command::new(pm, &root).arg("install"));
    let change = Change { name: name.into(), section, version: version.into() };
    for step in NodeEcosystem.change_steps(&root, &ws, &[change]).unwrap() {
        match step {
            Step::Run(command) => run(&command),
            Step::SetJson { file, keys, value } => {
                json_edit::set_string_in_file(Path::new(&file), &keys, &value).unwrap()
            }
            Step::SetToml { .. } | Step::WriteFile { .. } => unreachable!("Node writes JSON only"),
        }
    }
    let key = match section {
        Section::Dependencies => "dependencies",
        Section::DevDependencies => "devDependencies",
        _ => unreachable!(),
    };
    assert_eq!(manifest(&ws.dir)[key][name], saved, "{fixture}: saved range");
    assert_eq!(installed(&ws, name).as_deref(), Some(version), "{fixture}: installed");

    run_steps(NodeEcosystem.remove_steps(&root, &ws, &[name.into()]).unwrap());
    assert!(manifest(&ws.dir)[key].get(name).is_none(), "{fixture}: removed");
}

#[test]
#[ignore = "runs package managers over the network"]
fn npm() {
    update_then_remove("npm", ".", "typescript", Section::DevDependencies, "5.4.5", "~5.4.5");
}

#[test]
#[ignore = "runs package managers over the network"]
fn npm_workspace() {
    update_then_remove("npm-workspaces", "packages/b", "left-pad", Section::Dependencies, "1.2.0", "^1.2.0");
}

#[test]
#[ignore = "runs package managers over the network"]
fn pnpm() {
    update_then_remove("pnpm", ".", "left-pad", Section::Dependencies, "1.2.0", "^1.2.0");
}

#[test]
#[ignore = "runs package managers over the network"]
fn pnpm_workspace() {
    update_then_remove("pnpm-workspaces", "apps/web", "left-pad", Section::Dependencies, "1.2.0", "^1.2.0");
}

#[test]
#[ignore = "runs package managers over the network"]
fn yarn_workspace_root() {
    update_then_remove("yarn", ".", "left-pad", Section::Dependencies, "1.3.0", "^1.3.0");
}

#[test]
#[ignore = "runs package managers over the network"]
fn yarn_workspace() {
    update_then_remove("yarn", "packages/tool", "left-pad", Section::Dependencies, "1.3.0", "^1.3.0");
}

#[test]
#[ignore = "runs package managers over the network"]
fn bun() {
    update_then_remove("bun", ".", "left-pad", Section::Dependencies, "1.2.0", "^1.2.0");
}

#[test]
#[ignore = "runs package managers over the network"]
fn ranges() {
    set_range("npm-workspaces", "packages/b", "left-pad", "1.2.0", "1.2.0");
    set_range("pnpm", ".", "left-pad", "~1.1.0", "1.1.3");
    set_range("pnpm-workspaces", "apps/web", "left-pad", "1.2.0", "1.2.0");
    set_range("yarn", "packages/tool", "left-pad", "1.2.0", "1.2.0");
    set_range("bun", ".", "left-pad", "~1.1.0", "1.1.3");
}

/// Adds `name` with `range`; the manifest must say `range` and the install fit it.
fn add(fixture: &str, path: &str, name: &str, section: Section, range: &str, version: &str) {
    let dir = copy_of(fixture);
    let root: PathBuf = dunce::canonicalize(dir.path()).unwrap();
    let ws = workspace(&root, path);
    let pm = NodeEcosystem.detect(&root).unwrap().unwrap().package_manager.command();
    run(&Command::new(pm, &root).arg("install"));
    run_steps(NodeEcosystem.add_steps(&root, &ws, name, section, range).unwrap());
    let key = match section {
        Section::Dependencies => "dependencies",
        Section::DevDependencies => "devDependencies",
        Section::OptionalDependencies => "optionalDependencies",
        _ => unreachable!(),
    };
    assert_eq!(manifest(&ws.dir)[key][name], range, "{fixture}: saved range");
    assert_eq!(installed(&ws, name).as_deref(), Some(version), "{fixture}: installed");
}

#[test]
#[ignore = "runs package managers over the network"]
fn adding() {
    add("npm", ".", "is-number", Section::DevDependencies, "^6.0.0", "6.0.0");
    add("npm-workspaces", "packages/b", "is-number", Section::Dependencies, "6.0.0", "6.0.0");
    add("pnpm", ".", "is-number", Section::Dependencies, "6.0.0", "6.0.0");
    add("pnpm-workspaces", "apps/web", "is-number", Section::OptionalDependencies, "~6.0.0", "6.0.0");
    add("yarn", ".", "is-number", Section::Dependencies, "~6.0.0", "6.0.0");
    add("yarn", "packages/tool", "is-number", Section::DevDependencies, "6.0.0", "6.0.0");
    add("bun", ".", "is-number", Section::DevDependencies, "^6.0.0", "6.0.0");
    add("bun", ".", "is-number", Section::Dependencies, "6.0.0", "6.0.0");
}
