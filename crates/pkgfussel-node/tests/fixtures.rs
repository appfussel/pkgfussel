use pkgfussel_core::{
    Change, ConfigValue, Ecosystem, EcosystemInfo, EcosystemKind, ErrorKind, Package, PackageManager, Section, Source,
    Step, Workspace,
};
use pkgfussel_node::NodeEcosystem;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)
}

/// A copy of a fixture in a temporary folder, for the ones that need symlinks like an install makes.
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
    copy(&fixture(name), dir.path());
    dir
}

/// Makes `link` (relative to `root`) point to `target` (relative to the link's folder).
fn link(root: &Path, link: &str, target: &str) {
    let link = root.join(link);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, &link).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(target, &link).unwrap();
}

fn info(root: &Path) -> EcosystemInfo {
    NodeEcosystem.detect(root).unwrap().expect("a Node project")
}

fn workspace_paths(root: &Path) -> Vec<(String, String)> {
    NodeEcosystem.workspaces(root).unwrap().into_iter().map(|w| (w.path, w.name)).collect()
}

/// The packages of the workspace at `path`, as (name, section, installed version).
fn packages(root: &Path, path: &str) -> Vec<(String, Section, Option<String>)> {
    all_packages(root, path).into_iter().map(|p| (p.name, p.section, p.installed)).collect()
}

fn all_packages(root: &Path, path: &str) -> Vec<Package> {
    let workspace = NodeEcosystem.workspaces(root).unwrap().into_iter().find(|w| w.path == path).expect("workspace");
    NodeEcosystem.packages(&workspace).unwrap()
}

fn p(name: &str, section: Section, installed: Option<&str>) -> (String, Section, Option<String>) {
    (name.into(), section, installed.map(Into::into))
}

fn w(path: &str, name: &str) -> (String, String) {
    (path.into(), name.into())
}

use Section::*;

#[test]
fn npm() {
    let root = fixture("npm");
    assert_eq!(
        info(&root),
        EcosystemInfo {
            kind: EcosystemKind::Node,
            package_manager: PackageManager::Npm,
            package_manager_version: None,
            has_workspaces: false
        }
    );
    assert_eq!(workspace_paths(&root), [w(".", "fixture-npm")]);
    assert_eq!(
        packages(&root, "."),
        [
            p("@types/node", Dependencies, Some("20.11.30")),
            p("left-pad", Dependencies, Some("1.3.0")),
            p("my-lodash", Dependencies, Some("4.17.21")),
            p("typescript", DevDependencies, Some("5.4.5")),
            p("react", PeerDependencies, None),
            p("fsevents", OptionalDependencies, None),
        ]
    );
    let alias = all_packages(&root, ".").into_iter().find(|p| p.name == "my-lodash").unwrap();
    assert_eq!(alias.declared, "npm:lodash@^4.17.0");
    assert_eq!(alias.source, Source::Registry { name: "lodash".into(), range: "^4.17.0".into() });
}

#[test]
fn pnpm_through_symlinks() {
    let dir = copy_of("pnpm");
    let root = dir.path();
    link(root, "node_modules/left-pad", ".pnpm/left-pad@1.3.0/node_modules/left-pad");
    link(root, "node_modules/typescript", ".pnpm/typescript@5.4.5/node_modules/typescript");
    assert_eq!(info(root).package_manager, PackageManager::Pnpm);
    assert_eq!(
        packages(root, "."),
        [p("left-pad", Dependencies, Some("1.3.0")), p("typescript", DevDependencies, Some("5.4.5"))]
    );
}

#[test]
fn yarn_with_workspaces_object() {
    let root = fixture("yarn");
    let found = info(&root);
    assert_eq!((found.package_manager, found.has_workspaces), (PackageManager::Yarn, true));
    assert_eq!(workspace_paths(&root), [w(".", "fixture-yarn"), w("packages/tool", "@fixture/tool")]);
    // Hoisted to the root's node_modules.
    assert_eq!(packages(&root, "packages/tool"), [p("left-pad", Dependencies, Some("1.1.3"))]);
}

#[test]
fn bun() {
    let root = fixture("bun");
    assert_eq!(info(&root).package_manager, PackageManager::Bun);
    assert_eq!(
        packages(&root, "."),
        [p("left-pad", Dependencies, Some("1.3.0")), p("@types/bun", DevDependencies, Some("1.1.6"))]
    );
}

#[test]
fn npm_workspaces() {
    let dir = copy_of("npm-workspaces");
    let root = dir.path();
    // npm links every workspace into the root's node_modules.
    link(root, "node_modules/@fixture/a", "../../packages/a");
    let found = info(root);
    assert_eq!((found.package_manager, found.has_workspaces), (PackageManager::Npm, true));
    // `!packages/ignored` is left out, and so is a folder without package.json.
    assert_eq!(
        workspace_paths(root),
        [w(".", "fixture-npm-workspaces"), w("packages/a", "@fixture/a"), w("packages/b", "@fixture/b")]
    );
    assert_eq!(packages(root, "."), [p("typescript", DevDependencies, Some("5.4.5"))]);
    assert_eq!(packages(root, "packages/a"), [p("left-pad", Dependencies, Some("1.3.0"))]);
    // b has its own, older left-pad next to it, which wins over the hoisted one.
    assert_eq!(
        packages(root, "packages/b"),
        [p("@fixture/a", Dependencies, Some("1.0.0")), p("left-pad", Dependencies, Some("1.1.3"))]
    );
}

#[test]
fn pnpm_workspaces() {
    let dir = copy_of("pnpm-workspaces");
    let root = dir.path();
    link(root, "node_modules/typescript", ".pnpm/typescript@5.4.5/node_modules/typescript");
    link(root, "apps/web/node_modules/left-pad", "../../../node_modules/.pnpm/left-pad@1.3.0/node_modules/left-pad");
    link(root, "apps/web/node_modules/@demo/ui", "../../../../libs/ui");

    assert_eq!(
        info(root),
        EcosystemInfo {
            kind: EcosystemKind::Node,
            package_manager: PackageManager::Pnpm,
            package_manager_version: Some("9.15.0".into()),
            has_workspaces: true
        }
    );
    // From pnpm-workspace.yaml, not from `workspaces` in package.json; `**` goes deep, `!libs/legacy` is out.
    assert_eq!(
        workspace_paths(root),
        [
            w(".", "fixture-pnpm-workspaces"),
            w("apps/web", "@demo/web"),
            w("libs/nested/core", "@demo/core"),
            w("libs/ui", "@demo/ui")
        ]
    );
    let web = all_packages(root, "apps/web");
    assert_eq!(web[0].name, "@demo/ui");
    assert_eq!((&web[0].source, web[0].installed.as_deref()), (&Source::Workspace, Some("2.1.0")));
    assert_eq!((web[1].name.as_str(), web[1].installed.as_deref()), ("left-pad", Some("1.3.0")));

    let ts = &all_packages(root, ".")[0];
    assert_eq!((&ts.source, ts.installed.as_deref()), (&Source::Catalog { catalog: String::new() }, Some("5.4.5")));
}

#[test]
fn missing_node_modules_is_not_installed() {
    let root = fixture("missing-node-modules");
    assert_eq!(packages(&root, "."), [p("left-pad", Dependencies, None), p("typescript", DevDependencies, None)]);
}

#[test]
fn plug_n_play_is_unsupported() {
    let root = fixture("pnp");
    let found = info(&root);
    assert_eq!(
        (found.package_manager, found.package_manager_version.as_deref()),
        (PackageManager::Yarn, Some("4.5.0"))
    );
    let workspace = NodeEcosystem.workspaces(&root).unwrap().remove(0);
    let error = NodeEcosystem.packages(&workspace).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Unsupported);
    assert!(error.message.contains("Plug'n'Play"), "{}", error.message);
}

#[test]
fn yarn_berry_defaults_to_plug_n_play_before_install() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("package.json"), r#"{ "name": "berry", "dependencies": { "left-pad": "^1.3.0" } }"#)
        .unwrap();
    std::fs::write(root.join("yarn.lock"), "").unwrap();
    std::fs::write(root.join(".yarnrc.yml"), "enableTelemetry: false\n").unwrap();
    let workspace = NodeEcosystem.workspaces(root).unwrap().remove(0);
    assert_eq!(NodeEcosystem.packages(&workspace).unwrap_err().kind, ErrorKind::Unsupported);

    std::fs::write(root.join(".yarnrc.yml"), "nodeLinker: node-modules\n").unwrap();
    assert_eq!(packages(root, "."), [p("left-pad", Dependencies, None)]);
}

#[test]
fn not_a_node_project() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(NodeEcosystem.detect(dir.path()).unwrap(), None);
    assert_eq!(pkgfussel_core::detect(&fixture("npm"), &[&NodeEcosystem]).unwrap().len(), 1);
    assert!(pkgfussel_core::detect(dir.path(), &[&NodeEcosystem]).unwrap().is_empty());
}

#[test]
fn broken_manifest_is_a_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), "{ not json").unwrap();
    let error = NodeEcosystem.detect(dir.path()).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Invalid);
    assert!(error.message.contains("package.json"), "{}", error.message);
}

#[test]
fn open_a_project() {
    let project = pkgfussel_core::open(&fixture("pnpm-workspaces").join("apps/../"), &[&NodeEcosystem]).unwrap();
    assert_eq!(project.name, "pnpm-workspaces");
    assert!(!project.root.contains(".."), "{}", project.root);
    assert_eq!(project.ecosystems.len(), 1);

    let empty = tempfile::tempdir().unwrap();
    let error = pkgfussel_core::open(empty.path(), &[&NodeEcosystem]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotFound);
    assert!(error.message.contains("No package.json"), "{}", error.message);
    assert_eq!(
        pkgfussel_core::open(&empty.path().join("gone"), &[&NodeEcosystem]).unwrap_err().kind,
        ErrorKind::NotFound
    );
}

fn root_and_workspaces(root: &Path) -> Vec<Workspace> {
    NodeEcosystem.workspaces(root).unwrap()
}

fn shown(steps: &[Step]) -> Vec<String> {
    steps.iter().map(Step::display).collect()
}

fn change(name: &str, section: Section, version: &str) -> Change {
    Change { name: name.into(), section, version: version.into() }
}

#[test]
fn commands_keep_sections_and_ranges() {
    let root = fixture("npm");
    let ws = &root_and_workspaces(&root)[0];
    let changes = [
        change("left-pad", Section::Dependencies, "1.3.0"),
        change("my-lodash", Section::Dependencies, "4.17.21"),
        change("typescript", Section::DevDependencies, "5.4.5"),
        change("react", Section::PeerDependencies, "18.3.1"),
    ];
    let steps = NodeEcosystem.change_steps(&root, ws, &changes).unwrap();
    assert_eq!(
        shown(&steps),
        [
            "npm install left-pad@1.3.0 my-lodash@npm:lodash@4.17.21 --save-prefix=^",
            "npm install typescript@5.4.5 --save-dev --save-prefix=~",
            "npm install react@18.3.1 --save-peer --save-prefix=^",
        ]
    );
    assert!(steps.iter().all(|s| matches!(s, Step::Run(c) if Path::new(&c.cwd) == root)));
    let missing = NodeEcosystem.change_steps(&root, ws, &[change("left-pad", Section::DevDependencies, "1.3.0")]);
    assert_eq!(missing.unwrap_err().kind, ErrorKind::NotFound);
    let remove = remove_command(&root, ws, &["left-pad".into()]).unwrap();
    assert_eq!(remove.display(), "npm uninstall left-pad");
}

#[test]
fn commands_in_workspaces() {
    let root = fixture("npm-workspaces");
    let all = root_and_workspaces(&root);
    let member = all.iter().find(|w| !w.is_root()).unwrap();
    let remove = remove_command(&root, member, &["x".into()]).unwrap();
    assert_eq!(remove.display(), format!("npm uninstall --workspace {} x", member.path));
    assert_eq!(Path::new(&remove.cwd), root);

    let root = fixture("pnpm-workspaces");
    let all = root_and_workspaces(&root);
    let top = remove_command(&root, &all[0], &["x".into()]).unwrap();
    assert_eq!(top.display(), "pnpm remove --workspace-root x");
    let member = all.iter().find(|w| !w.is_root()).unwrap();
    let inner = remove_command(&root, member, &["x".into()]).unwrap();
    assert_eq!((inner.display().as_str(), Path::new(&inner.cwd)), ("pnpm remove x", Path::new(&member.dir)));
    // A catalog keeps its version in pnpm-workspace.yaml.
    let typescript = change("typescript", Section::DevDependencies, "5.5.0");
    let catalog = NodeEcosystem.change_steps(&root, &all[0], &[typescript]);
    assert_eq!(catalog.unwrap_err().kind, ErrorKind::Unsupported);

    // Yarn 1 without .yarnrc.yml needs its flag in the root of a monorepo.
    let root = fixture("yarn");
    let all = root_and_workspaces(&root);
    let left_pad = change("left-pad", Section::Dependencies, "1.3.0");
    let top = NodeEcosystem.change_steps(&root, &all[0], &[left_pad]).unwrap();
    assert_eq!(shown(&top), ["yarn add --ignore-workspace-root-check left-pad@^1.3.0".to_owned(),]);

    // The others install exactly and put the range back.
    let root = fixture("pnpm");
    let all = root_and_workspaces(&root);
    let left_pad = change("left-pad", Section::Dependencies, "1.2.0");
    let manifest = Path::new(&all[0].dir).join("package.json");
    assert_eq!(
        shown(&NodeEcosystem.change_steps(&root, &all[0], &[left_pad]).unwrap()),
        [
            "pnpm add left-pad@1.2.0 --save-exact".to_owned(),
            format!("set dependencies.left-pad to ^1.2.0 in {}", manifest.display()),
            "pnpm install".to_owned(),
        ]
    );

    // `latest` as a range is kept as `^`.
    let root = fixture("bun");
    let all = root_and_workspaces(&root);
    let types = change("@types/bun", Section::DevDependencies, "1.1.0");
    let dev = shown(&NodeEcosystem.change_steps(&root, &all[0], &[types]).unwrap());
    assert_eq!(dev[0], "bun add @types/bun@1.1.0 --dev --exact");
    assert!(dev[1].starts_with("set devDependencies.@types/bun to ^1.1.0"), "{}", dev[1]);
}

#[test]
fn descriptions_come_from_the_installed_manifest() {
    let root = fixture("npm");
    let all = all_packages(&root, ".");
    let left_pad = all.iter().find(|p| p.name == "left-pad").unwrap();
    let text = std::fs::read_to_string(root.join("node_modules/left-pad/package.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(left_pad.description.as_deref(), manifest["description"].as_str());
    assert!(left_pad.description.is_some());
    // Not installed: nothing to read.
    let missing = all_packages(&fixture("missing-node-modules"), ".");
    assert!(missing.iter().all(|p| p.description.is_none()));
}

#[test]
fn ranges_are_checked_before_anything_runs() {
    let root = fixture("npm");
    let ws = NodeEcosystem.workspaces(&root).unwrap().remove(0);
    let steps = NodeEcosystem.range_steps(&root, &ws, "left-pad", Section::Dependencies, " ~1.2.0 ").unwrap();
    assert!(
        matches!(&steps[0], Step::SetJson { keys, value, .. } if keys == &["dependencies", "left-pad"] && value == "~1.2.0")
    );
    assert!(matches!(&steps[1], Step::Run(c) if c.args == ["install"]));
    assert!(NodeEcosystem.range_steps(&root, &ws, "left-pad", Section::Dependencies, "^1.x.y").is_err());
    assert!(NodeEcosystem.range_steps(&root, &ws, "nope", Section::Dependencies, "1.0.0").is_err());
}

#[test]
fn config_files_follow_the_package_manager() {
    let names = |fixture_name: &str| -> Vec<String> {
        NodeEcosystem.config_files(&fixture(fixture_name)).unwrap().into_iter().map(|f| f.name).collect()
    };
    assert_eq!(names("npm"), [".npmrc"]);
    assert_eq!(names("pnpm"), [".npmrc", "pnpm-workspace.yaml"]);
    assert_eq!(names("yarn"), [".yarnrc", ".npmrc"]);
    assert_eq!(names("bun"), ["bunfig.toml", ".npmrc"]);
}

#[test]
fn config_files_are_written_and_deleted() {
    let dir = copy_of("npm");
    let root = dir.path();
    NodeEcosystem.save_config_file(root, ".npmrc", Some("save-exact=true\n")).unwrap();
    let file = NodeEcosystem.config_files(root).unwrap().remove(0);
    assert!(file.exists);
    assert_eq!(file.content, "save-exact=true\n");
    NodeEcosystem.save_config_file(root, ".npmrc", None).unwrap();
    assert!(!NodeEcosystem.config_files(root).unwrap()[0].exists);
    // Nothing outside the known files.
    assert!(NodeEcosystem.save_config_file(root, "package.json", Some("{}")).is_err());
    assert!(NodeEcosystem.save_config_file(root, "../.npmrc", Some("x")).is_err());
    assert!(std::fs::read_dir(root).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with("-tmp")));
}

#[test]
fn single_settings_change_in_place() {
    let dir = copy_of("bun");
    let root = dir.path();
    let key = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let on = ConfigValue::Text { value: "true".into() };
    // bunfig.toml is not there yet: setting a value creates it.
    NodeEcosystem.set_config_value(root, "bunfig.toml", &key(&["install", "exact"]), Some(&on)).unwrap();
    NodeEcosystem.set_config_value(root, ".npmrc", &key(&["save-exact"]), Some(&on)).unwrap();
    let files = NodeEcosystem.config_files(root).unwrap();
    assert_eq!(files[0].content.trim(), "[install]\nexact = true");
    assert_eq!(files[0].entries.as_deref().unwrap()[0].key, key(&["install", "exact"]));
    assert_eq!(files[1].content, "save-exact=true\n");
    // Removing the last setting leaves an empty file, which still reads.
    NodeEcosystem.set_config_value(root, "bunfig.toml", &key(&["install", "exact"]), None).unwrap();
    assert_eq!(NodeEcosystem.config_files(root).unwrap()[0].entries.as_deref(), Some(&[][..]));
    // Broken TOML: no settings, but a reason, and the text still comes through.
    NodeEcosystem.save_config_file(root, "bunfig.toml", Some("[install\n")).unwrap();
    let broken = &NodeEcosystem.config_files(root).unwrap()[0];
    assert!(broken.entries.is_none() && broken.problem.is_some());
    assert!(NodeEcosystem.set_config_value(root, "package.json", &key(&["x"]), Some(&on)).is_err());
}

#[test]
fn dependencies_follow_node_resolution() {
    let dir = copy_of("npm");
    let root = dir.path();
    let modules = root.join("node_modules");
    std::fs::write(
        modules.join("left-pad/package.json"),
        r#"{ "name": "left-pad", "version": "1.3.0", "dependencies": { "typescript": "*", "inner": "^2" } }"#,
    )
    .unwrap();
    std::fs::create_dir_all(modules.join("left-pad/node_modules/inner")).unwrap();
    std::fs::write(
        modules.join("left-pad/node_modules/inner/package.json"),
        r#"{ "name": "inner", "version": "2.0.0" }"#,
    )
    .unwrap();

    let workspace = NodeEcosystem.workspaces(root).unwrap().remove(0);
    let graph = NodeEcosystem.dependencies(root, &workspace).unwrap();
    let node = |name: &str| graph.roots.iter().find(|r| r.name == name).and_then(|r| r.node).expect(name);
    let names = |i: u32| {
        let mut names: Vec<_> =
            graph.nodes[i as usize].deps.iter().map(|&d| graph.nodes[d as usize].name.clone()).collect();
        names.sort();
        names
    };
    assert_eq!(names(node("left-pad")), ["inner", "typescript"]);
    // Shared with the workspace itself: the same node, not a copy.
    assert!(graph.nodes[node("left-pad") as usize].deps.contains(&node("typescript")));
    let inner = graph.nodes.iter().find(|n| n.name == "inner").unwrap();
    assert_eq!(inner.version.as_deref(), Some("2.0.0"));
    // Declared but not installed: a root without a node.
    let missing = NodeEcosystem
        .dependencies(
            &fixture("missing-node-modules"),
            &NodeEcosystem.workspaces(&fixture("missing-node-modules")).unwrap().remove(0),
        )
        .unwrap();
    assert!(missing.roots.iter().all(|r| r.node.is_none()) && missing.nodes.is_empty());
}

/// The one command Node runs to remove `names`.
fn remove_command(root: &Path, ws: &Workspace, names: &[String]) -> pkgfussel_core::Result<pkgfussel_core::Command> {
    match NodeEcosystem.remove_steps(root, ws, names)?.as_slice() {
        [Step::Run(command)] => Ok(command.clone()),
        steps => panic!("one command expected, got {steps:?}"),
    }
}
