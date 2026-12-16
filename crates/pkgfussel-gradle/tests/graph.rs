use pkgfussel_core::{Ecosystem, Section};
use pkgfussel_gradle::GradleEcosystem;
use std::path::Path;

fn write(root: &Path, files: &[(String, String)]) {
    for (path, text) in files {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    }
}

/// A module in the cache: its pom and a jar of `size` bytes.
fn module(name: &str, version: &str, deps: &str, size: usize) -> Vec<(String, String)> {
    let dir = format!("org.demo/{name}/{version}/abc");
    vec![
        (
            format!("{dir}/{name}-{version}.pom"),
            format!(
                "<project><groupId>org.demo</groupId><artifactId>{name}</artifactId><version>{version}</version>\
                 <dependencies>{deps}</dependencies></project>"
            ),
        ),
        (format!("{dir}/{name}-{version}.jar"), "x".repeat(size)),
    ]
}

fn dep(name: &str, version: &str, extra: &str) -> String {
    format!(
        "<dependency><groupId>org.demo</groupId><artifactId>{name}</artifactId><version>{version}</version>{extra}</dependency>"
    )
}

#[test]
fn highest_version_wins_and_projects_pass_on_their_runtime() {
    let home = tempfile::tempdir().unwrap();
    let bom = (
        "org.demo/bom/1.0/abc/bom-1.0.pom".to_owned(),
        "<project><groupId>org.demo</groupId><artifactId>bom</artifactId><version>1.0</version><dependencyManagement>\
         <dependencies><dependency><groupId>org.demo</groupId><artifactId>log</artifactId><version>3.0</version></dependency>\
         </dependencies></dependencyManagement></project>"
            .to_owned(),
    );
    let files: Vec<(String, String)> = [
        module("http", "1.0", &[dep("json", "1.0", ""), dep("mock", "1.0", "<scope>test</scope>")].concat(), 100),
        module("cache", "1.0", &[dep("json", "2.0", ""), dep("log", "1.0", "")].concat(), 200),
        module("json", "1.0", "", 10),
        module("json", "2.0", &dep("log", "2.0", ""), 20),
        module("log", "1.0", "", 1),
        module("log", "2.0", "", 2),
        module("log", "3.0", "", 3),
        module("mock", "1.0", "", 5),
        // A multiplatform module: only metadata for itself, its JVM part with the jar.
        vec![("org.demo/kmp/1.0/abc/kmp-metadata-1.0.jar".to_owned(), "m".repeat(7))],
        module("kmp-jvm", "1.0", "", 50),
        vec![bom],
        // A plugin: its marker points to its module, which wants an older log.
        vec![(
            "org.demo.tool/org.demo.tool.gradle.plugin/1.0/abc/org.demo.tool.gradle.plugin-1.0.pom".to_owned(),
            format!(
                "<project><groupId>org.demo.tool</groupId><artifactId>org.demo.tool.gradle.plugin</artifactId>\
                 <version>1.0</version><dependencies>{}</dependencies></project>",
                dep("tool", "1.0", "")
            ),
        )],
        module("tool", "1.0", &dep("log", "1.0", ""), 400),
    ]
    .concat();
    write(&home.path().join("caches/modules-2/files-2.1"), &files);
    // SAFETY of the test: the only test in this binary.
    unsafe { std::env::set_var("GRADLE_USER_HOME", home.path()) };

    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    let build = |s: &str| s.to_owned();
    write(
        &root,
        &[
            (build("settings.gradle.kts"), build("include(\":app\", \":core\")\n")),
            (
                build("app/build.gradle.kts"),
                build(
                    "plugins {\n    id(\"org.demo.tool\") version \"1.0\"\n}\ndependencies {\n    implementation(project(\":core\"))\n    implementation(\"org.demo:http:1.0\")\n\
                     implementation(platform(\"org.demo:bom:1.0\"))\n    implementation(\"org.demo:kmp:1.0\")\n    testImplementation(\"org.demo:mock:1.0\")\n}\n",
                ),
            ),
            (
                build("core/build.gradle.kts"),
                build(
                    "dependencies {\n    implementation(\"org.demo:cache:1.0\")\n    testImplementation(\"org.demo:mock:1.0\")\n}\n",
                ),
            ),
        ],
    );
    let workspaces = GradleEcosystem.workspaces(&root).unwrap();
    let app = &workspaces[1];
    let graph = GradleEcosystem.dependencies(&root, app).unwrap();
    let node = |n: &str| graph.nodes.iter().find(|x| x.name == n);
    let version = |n: &str| node(n).and_then(|x| x.version.clone());
    let deps = |n: &str| {
        let mut d: Vec<&str> = node(n).unwrap().deps.iter().map(|&i| graph.nodes[i as usize].name.as_str()).collect();
        d.sort();
        d
    };
    // core brings json 2.0, which beats http's 1.0; the platform lifts log to 3.0.
    assert_eq!(version("org.demo:json").as_deref(), Some("2.0"));
    assert_eq!(version("org.demo:log").as_deref(), Some("3.0"));
    assert_eq!(deps("core"), ["org.demo:cache"]);
    assert_eq!(deps("org.demo:http"), ["org.demo:json"]);
    assert_eq!(deps("org.demo:json"), ["org.demo:log"]);
    assert_eq!(deps("org.demo:kmp"), ["org.demo:kmp-jvm"]);
    // The plugin is resolved apart: its older log stays its own, the project keeps 3.0.
    assert_eq!(deps("org.demo.tool"), ["org.demo:tool"]);
    assert_eq!(deps("org.demo:tool"), ["org.demo:log"]);
    let logs: Vec<&str> =
        graph.nodes.iter().filter(|n| n.name == "org.demo:log").filter_map(|n| n.version.as_deref()).collect();
    assert_eq!(logs, ["3.0", "1.0"]);
    // mock only as app's own test dependency, not from http or core.
    let roots: Vec<(&str, Section)> = graph.roots.iter().map(|r| (r.name.as_str(), r.section)).collect();
    assert!(roots.contains(&("org.demo:mock", Section::DevDependencies)));
    assert!(node("org.demo:mock").unwrap().deps.is_empty());

    let sizes = GradleEcosystem.sizes(&root, app, &|_, _| {}).unwrap();
    // core, the bom, http, cache, json 2.0, log 3.0, mock, kmp and kmp-jvm; kmp weighs what its JVM part does.
    // The plugin adds its marker, tool and log 1.0.
    assert_eq!(sizes.count, 12);
    let tool = sizes.packages.iter().find(|p| p.entry.package == "org.demo.tool").unwrap();
    assert!(tool.installed >= 400);
    let kmp = sizes.packages.iter().find(|p| p.entry.package == "org.demo:kmp").unwrap();
    assert_eq!(kmp.entry.size, sizes.packages.iter().find(|p| p.entry.package == "org.demo:kmp").unwrap().installed);
    assert!(kmp.entry.size > 0);
    assert!(sizes.total >= 100 + 200 + 20 + 3 + 5);
}
