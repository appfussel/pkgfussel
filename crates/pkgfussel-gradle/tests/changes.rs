use pkgfussel_core::{Change, Ecosystem, Section, Step, Workspace};
use pkgfussel_gradle::GradleEcosystem;
use std::path::Path;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    }
}

/// Writes what the steps write; nothing runs.
fn apply(steps: Vec<Step>) {
    for step in steps {
        if let Step::WriteFile { file, content, .. } = step {
            std::fs::write(file, content).unwrap();
        }
    }
}

fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}

const CATALOG: &str = r#"[versions]
ktor = "3.5.1"

[libraries]
guava = "com.google.guava:guava:33.3.1-jre"
ktor-client-core = { module = "io.ktor:ktor-client-core", version.ref = "ktor" }
ktor-client-cio = { module = "io.ktor:ktor-client-cio", version.ref = "ktor" }
junit-jupiter = { module = "org.junit.jupiter:junit-jupiter" }

[bundles]
ktor = ["ktor-client-core", "ktor-client-cio"]

[plugins]
kotlin-jvm = { id = "org.jetbrains.kotlin.jvm", version = "2.2.10" }
"#;

const APP: &str = r#"plugins {
    alias(libs.plugins.kotlin.jvm)
    id("com.diffplug.spotless") version "7.0.0"
}

val okhttpVersion: String by project

dependencies {
    implementation(libs.guava)
    implementation(libs.bundles.ktor)
    // implementation("com.squareup.okhttp3:okhttp:4.0.0")
    implementation("com.squareup.okhttp3:okhttp:$okhttpVersion")
    implementation(platform("org.demo:demo-bom:1.0"))
    implementation("org.demo:lib")
    implementation("org.demo:lonely")
    testImplementation(libs.junit.jupiter)
    testImplementation(kotlin("test"))
}
"#;

const LEGACY: &str = r#"ext {
    lang3Version = '3.16.0'
}

dependencies {
    implementation group: 'commons-io', name: 'commons-io', version: '2.16.1'
    implementation "org.apache.commons:commons-lang3:${lang3Version}"
    testImplementation 'junit:junit:4.13.2'
}
"#;

/// A Gradle cache with the pom of `org.demo:demo-bom`, set up once for every test here.
fn cache() {
    static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        let home = tempfile::tempdir().unwrap();
        write(
            &home.path().join("caches/modules-2/files-2.1"),
            &[(
                "org.demo/demo-bom/1.0/abc/demo-bom-1.0.pom",
                "<project><groupId>org.demo</groupId><artifactId>demo-bom</artifactId><version>1.0</version>\
                 <dependencyManagement><dependencies><dependency><groupId>org.demo</groupId><artifactId>lib</artifactId>\
                 <version>4.2</version></dependency></dependencies></dependencyManagement></project>",
            )],
        );
        // SAFETY of the test: set once, before any test here reads it.
        unsafe { std::env::set_var("GRADLE_USER_HOME", home.path()) };
        home
    });
}

fn build() -> (tempfile::TempDir, Workspace, Workspace) {
    cache();
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    write(
        &root,
        &[
            ("settings.gradle.kts", "include(\":app\", \":legacy\")\n"),
            ("gradle/libs.versions.toml", CATALOG),
            ("gradle.properties", "org.gradle.parallel=true\nokhttpVersion = 5.1.0\n"),
            ("app/build.gradle.kts", APP),
            ("legacy/build.gradle", LEGACY),
        ],
    );
    let workspaces = GradleEcosystem.workspaces(&root).unwrap();
    (dir, workspaces[1].clone(), workspaces[2].clone())
}

fn change(name: &str, version: &str) -> Change {
    Change { name: name.into(), section: Section::Dependencies, version: version.into() }
}

#[test]
fn versions_change_where_they_are_written() {
    let (dir, app, legacy) = build();
    let root = dunce::canonicalize(dir.path()).unwrap();
    let steps = GradleEcosystem
        .change_steps(
            &root,
            &app,
            &[
                change("com.google.guava:guava", "33.8.0-jre"),
                change("io.ktor:ktor-client-core", "3.6.2"),
                change("io.ktor:ktor-client-cio", "3.6.2"),
                change("com.squareup.okhttp3:okhttp", "5.5.1"),
                change("org.demo:lib", "4.3"),
                change("org.demo:lonely", "0.9"),
                change("org.junit.jupiter:junit-jupiter", "6.1.3"),
                change("org.jetbrains.kotlin.jvm", "2.5.0"),
                change("com.diffplug.spotless", "7.1.0"),
            ],
        )
        .unwrap();
    // The catalog, gradle.properties and the script, each written once. With Gradle installed an
    // init script outside the project is written too.
    let written =
        steps.iter().filter(|s| matches!(s, Step::WriteFile { file, .. } if Path::new(file).starts_with(&root)));
    assert_eq!(written.count(), 3);
    apply(steps);
    let catalog = read(&root, "gradle/libs.versions.toml");
    assert!(catalog.contains("ktor = \"3.6.2\"\n"));
    assert!(catalog.contains("guava = \"com.google.guava:guava:33.8.0-jre\""));
    assert!(catalog.contains("junit-jupiter = { module = \"org.junit.jupiter:junit-jupiter\", version = \"6.1.3\" }"));
    assert!(catalog.contains("id = \"org.jetbrains.kotlin.jvm\", version = \"2.5.0\""));
    assert_eq!(read(&root, "gradle.properties"), "org.gradle.parallel=true\nokhttpVersion = 5.5.1\n");
    let script = read(&root, "app/build.gradle.kts");
    assert!(script.contains("id(\"com.diffplug.spotless\") version \"7.1.0\""));
    // A platform's version is changed in the platform; one without it gets a version of its own.
    assert!(script.contains("implementation(platform(\"org.demo:demo-bom:4.3\"))"));
    assert!(script.contains("implementation(\"org.demo:lib\")"));
    assert!(script.contains("implementation(\"org.demo:lonely:0.9\")"));
    assert!(script.contains("// implementation(\"com.squareup.okhttp3:okhttp:4.0.0\")"));

    let err =
        GradleEcosystem.change_steps(&root, &app, &[change("org.jetbrains.kotlin:kotlin-test", "2.5.0")]).unwrap_err();
    assert!(err.to_string().contains("Kotlin plugin"), "{err}");
    assert!(GradleEcosystem.range_steps(&root, &app, "com.google.guava:guava", Section::Dependencies, "^33").is_err());
    apply(GradleEcosystem.range_steps(&root, &app, "com.google.guava:guava", Section::Dependencies, "33.+").unwrap());
    assert!(read(&root, "gradle/libs.versions.toml").contains("com.google.guava:guava:33.+\""));

    apply(
        GradleEcosystem
            .change_steps(
                &root,
                &legacy,
                &[change("commons-io:commons-io", "2.22.0"), change("org.apache.commons:commons-lang3", "3.22.0")],
            )
            .unwrap(),
    );
    let groovy = read(&root, "legacy/build.gradle");
    assert!(groovy.contains("lang3Version = '3.22.0'"));
    assert!(groovy.contains("name: 'commons-io', version: '2.22.0'"));
    assert!(groovy.contains("\"org.apache.commons:commons-lang3:${lang3Version}\""));
}

#[test]
fn adding_and_removing() {
    let (dir, app, legacy) = build();
    let root = dunce::canonicalize(dir.path()).unwrap();
    apply(
        GradleEcosystem.add_steps(&root, &app, "com.google.code.gson:gson", Section::Dependencies, "2.15.0").unwrap(),
    );
    assert!(read(&root, "gradle/libs.versions.toml").contains(
        "junit-jupiter = { module = \"org.junit.jupiter:junit-jupiter\" }\ngson = { module = \"com.google.code.gson:gson\", version = \"2.15.0\" }\n\n[bundles]"
    ));
    assert!(
        read(&root, "app/build.gradle.kts")
            .contains("implementation(\"org.demo:lonely\")\n    implementation(libs.gson)\n")
    );
    // A test dependency goes after the other test ones; the catalog's entry is used again, unless
    // another version is wanted.
    apply(
        GradleEcosystem
            .add_steps(&root, &app, "com.google.guava:guava", Section::DevDependencies, "33.3.1-jre")
            .unwrap(),
    );
    apply(
        GradleEcosystem
            .add_steps(&root, &legacy, "com.google.guava:guava", Section::Dependencies, "33.8.0-jre")
            .unwrap(),
    );
    assert!(read(&root, "legacy/build.gradle").contains("implementation 'com.google.guava:guava:33.8.0-jre'\n"));
    assert!(read(&root, "gradle/libs.versions.toml").contains("com.google.guava:guava:33.3.1-jre"));
    assert!(
        read(&root, "app/build.gradle.kts")
            .contains("testImplementation(kotlin(\"test\"))\n    testImplementation(libs.guava)\n}")
    );

    // Without a catalog the coordinates go into the script.
    std::fs::remove_file(root.join("gradle/libs.versions.toml")).unwrap();
    apply(
        GradleEcosystem
            .add_steps(&root, &legacy, "org.projectlombok:lombok", Section::PeerDependencies, "1.18.36")
            .unwrap(),
    );
    assert!(
        read(&root, "legacy/build.gradle")
            .contains("testImplementation 'junit:junit:4.13.2'\n    compileOnly 'org.projectlombok:lombok:1.18.36'\n}")
    );
    assert!(GradleEcosystem.add_steps(&root, &legacy, "lombok", Section::Dependencies, "1.0").is_err());

    apply(
        GradleEcosystem.remove_steps(&root, &legacy, &["commons-io:commons-io".into(), "junit:junit".into()]).unwrap(),
    );
    let groovy = read(&root, "legacy/build.gradle");
    assert!(!groovy.contains("commons-io") && !groovy.contains("junit"), "{groovy}");
    assert!(groovy.contains("dependencies {\n    implementation \"org.apache.commons"));
}

#[test]
fn removing_from_a_script_with_a_catalog() {
    let (dir, app, _) = build();
    let root = dunce::canonicalize(dir.path()).unwrap();
    let err = GradleEcosystem.remove_steps(&root, &app, &["io.ktor:ktor-client-cio".into()]).unwrap_err();
    assert!(err.to_string().contains("bundle ktor"), "{err}");
    apply(
        GradleEcosystem
            .remove_steps(
                &root,
                &app,
                &["com.google.guava:guava".into(), "com.diffplug.spotless".into(), "org.jetbrains.kotlin.jvm".into()],
            )
            .unwrap(),
    );
    let script = read(&root, "app/build.gradle.kts");
    assert!(script.starts_with("plugins {\n}\n"), "{script}");
    assert!(!script.contains("libs.guava"));
    // The catalog keeps its entries for other projects.
    assert!(read(&root, "gradle/libs.versions.toml").contains("guava ="));
}

#[test]
fn multiplatform_source_sets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    write(
        &root,
        &[
            ("settings.gradle.kts", "include(\":shared\")\n"),
            (
                "shared/build.gradle.kts",
                "kotlin {\n    sourceSets {\n        androidMain.dependencies {\n            implementation(\"io.ktor:ktor-client-android:3.5.1\")\n        }\n        commonMain.dependencies {\n            implementation(\"io.ktor:ktor-client-core:3.5.1\")\n        }\n    }\n}\n",
            ),
        ],
    );
    let shared = GradleEcosystem.workspaces(&root).unwrap()[1].clone();
    let platforms: Vec<Vec<String>> =
        GradleEcosystem.packages(&shared).unwrap().into_iter().map(|p| p.platforms).collect();
    assert_eq!(platforms, [vec!["android".to_owned()], vec!["common".to_owned()]]);
    let sections: Vec<Section> = GradleEcosystem.packages(&shared).unwrap().iter().map(|p| p.section).collect();
    assert_eq!(sections, [Section::Dependencies, Section::Dependencies]);
    apply(
        GradleEcosystem
            .add_steps(&root, &shared, "com.google.code.gson:gson", Section::Dependencies, "2.15.0")
            .unwrap(),
    );
    apply(GradleEcosystem.add_steps(&root, &shared, "io.mockk:mockk", Section::DevDependencies, "1.14.0").unwrap());
    assert_eq!(
        read(&root, "shared/build.gradle.kts"),
        "kotlin {\n    sourceSets {\n        androidMain.dependencies {\n            implementation(\"io.ktor:ktor-client-android:3.5.1\")\n        }\n        commonMain.dependencies {\n            implementation(\"io.ktor:ktor-client-core:3.5.1\")\n            implementation(\"com.google.code.gson:gson:2.15.0\")\n        }\n        commonTest.dependencies {\n            implementation(\"io.mockk:mockk:1.14.0\")\n        }\n    }\n}\n"
    );
    let mockk = GradleEcosystem.packages(&shared).unwrap().into_iter().find(|p| p.name == "io.mockk:mockk").unwrap();
    assert_eq!(mockk.section, Section::DevDependencies);
    apply(GradleEcosystem.remove_steps(&root, &shared, &["io.mockk:mockk".into()]).unwrap());
    assert!(read(&root, "shared/build.gradle.kts").contains("commonTest.dependencies {\n        }"));
}

#[test]
fn downloading_runs_the_wrapper_with_a_task_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    write(
        &root,
        &[("settings.gradle.kts", "include(\":libs:util\")\n"), ("libs/util/build.gradle.kts", ""), ("gradlew", "")],
    );
    let util = GradleEcosystem.workspaces(&root).unwrap()[1].clone();
    let steps = GradleEcosystem.install_steps(&root, &util).unwrap();
    let [Step::WriteFile { file, content, .. }, Step::Run(command)] = &steps[..] else { panic!("{steps:?}") };
    assert!(content.contains("tasks.register(\"downloadDependencies\")"));
    assert!(command.display().contains(&format!("--init-script {file}")), "{}", command.display());
    assert!(command.display().ends_with(":libs:util:downloadDependencies"), "{}", command.display());
}

#[test]
fn adding_for_a_platform() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    write(
        &root,
        &[
            ("settings.gradle.kts", "include(\":shared\")\ninclude(\":plain\")\n"),
            ("plain/build.gradle.kts", "dependencies {\n}\n"),
            (
                "shared/build.gradle.kts",
                "kotlin {\n    sourceSets {\n        androidMain.dependencies {\n            implementation(\"io.ktor:ktor-client-android:3.5.1\")\n        }\n        commonMain.dependencies {\n            implementation(\"io.ktor:ktor-client-core:3.5.1\")\n        }\n        commonTest.dependencies {\n            implementation(kotlin(\"test\"))\n        }\n    }\n}\n",
            ),
        ],
    );
    let workspaces = GradleEcosystem.workspaces(&root).unwrap();
    let (plain, shared) = (&workspaces[1], &workspaces[2]);
    let add = |name: &str, section, platform: &str| {
        let platforms = [platform.to_owned()];
        apply(GradleEcosystem.add_platform_steps(&root, shared, name, section, "1.0", &platforms).unwrap());
    };
    add("com.example:android-only", Section::Dependencies, "android");
    add("io.ktor:ktor-client-darwin", Section::Dependencies, "ios");
    add("com.example:robolectric", Section::DevDependencies, "android");
    assert_eq!(
        read(&root, "shared/build.gradle.kts"),
        "kotlin {\n    sourceSets {\n        androidMain.dependencies {\n            implementation(\"io.ktor:ktor-client-android:3.5.1\")\n            implementation(\"com.example:android-only:1.0\")\n        }\n        commonMain.dependencies {\n            implementation(\"io.ktor:ktor-client-core:3.5.1\")\n        }\n        iosMain.dependencies {\n            implementation(\"io.ktor:ktor-client-darwin:1.0\")\n        }\n        commonTest.dependencies {\n            implementation(kotlin(\"test\"))\n        }\n        androidUnitTest.dependencies {\n            implementation(\"com.example:robolectric:1.0\")\n        }\n    }\n}\n"
    );
    let platforms = |name: &str| {
        GradleEcosystem.packages(shared).unwrap().into_iter().find(|p| p.name == name).map(|p| (p.section, p.platforms))
    };
    assert_eq!(platforms("io.ktor:ktor-client-darwin"), Some((Section::Dependencies, vec!["ios".to_owned()])));
    assert_eq!(platforms("com.example:robolectric"), Some((Section::DevDependencies, vec!["android".to_owned()])));
    assert!(
        GradleEcosystem
            .add_platform_steps(&root, plain, "a:b", Section::Dependencies, "1.0", &["ios".to_owned()])
            .is_err()
    );
}

#[test]
fn adding_for_several_platforms_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    write(
        &root,
        &[
            ("settings.gradle.kts", "include(\":shared\")\n"),
            (
                "shared/build.gradle.kts",
                "kotlin {\n    sourceSets {\n        commonMain.dependencies {\n            implementation(\"io.ktor:ktor-client-core:3.5.1\")\n        }\n    }\n}\n",
            ),
        ],
    );
    let shared = GradleEcosystem.workspaces(&root).unwrap()[1].clone();
    let platforms = ["jvm".to_owned(), "ios".to_owned()];
    apply(
        GradleEcosystem
            .add_platform_steps(&root, &shared, "com.example:io", Section::Dependencies, "2.0", &platforms)
            .unwrap(),
    );
    assert_eq!(
        read(&root, "shared/build.gradle.kts"),
        "kotlin {\n    sourceSets {\n        commonMain.dependencies {\n            implementation(\"io.ktor:ktor-client-core:3.5.1\")\n        }\n        jvmMain.dependencies {\n            implementation(\"com.example:io:2.0\")\n        }\n        iosMain.dependencies {\n            implementation(\"com.example:io:2.0\")\n        }\n    }\n}\n"
    );
    let package = GradleEcosystem.packages(&shared).unwrap().into_iter().find(|p| p.name == "com.example:io").unwrap();
    assert_eq!(package.platforms, ["jvm", "ios"]);
}

#[test]
fn plugin_versions_from_the_settings() {
    cache();
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    write(
        &root,
        &[
            (
                "settings.gradle.kts",
                "pluginManagement {\n    plugins {\n        id(\"com.diffplug.spotless\") version \"7.0.0\"\n        \
                 id(\"org.unused\") version \"1.0\"\n    }\n}\nplugins {\n    \
                 id(\"org.gradle.toolchains.foojay-resolver-convention\") version \"1.0.0\"\n}\ninclude(\":app\")\n",
            ),
            ("app/build.gradle.kts", "plugins {\n    id(\"com.diffplug.spotless\")\n}\n"),
        ],
    );
    let workspaces = GradleEcosystem.workspaces(&root).unwrap();
    let plugins = |w: &Workspace| {
        let mut p: Vec<(String, String)> = GradleEcosystem
            .packages(w)
            .unwrap()
            .into_iter()
            .filter(|p| p.section == Section::BuildDependencies)
            .map(|p| (p.name, p.declared))
            .collect();
        p.sort();
        p
    };
    // The root has what the settings apply, the project the version pluginManagement gives it;
    // a plugin only pluginManagement names is nobody's.
    assert_eq!(plugins(&workspaces[0]), [("org.gradle.toolchains.foojay-resolver-convention".into(), "1.0.0".into())]);
    assert_eq!(plugins(&workspaces[1]), [("com.diffplug.spotless".into(), "7.0.0".into())]);

    let mut spotless = change("com.diffplug.spotless", "7.1.0");
    spotless.section = Section::BuildDependencies;
    apply(GradleEcosystem.change_steps(&root, &workspaces[1], &[spotless]).unwrap());
    assert!(read(&root, "settings.gradle.kts").contains("id(\"com.diffplug.spotless\") version \"7.1.0\""));
    assert_eq!(read(&root, "app/build.gradle.kts"), "plugins {\n    id(\"com.diffplug.spotless\")\n}\n");
}

#[test]
fn several_catalogs() {
    cache();
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    write(
        &root,
        &[
            (
                "settings.gradle.kts",
                "dependencyResolutionManagement {\n    versionCatalogs {\n        create(\"tools\") {\n            \
                 from(files(\"gradle/tools.versions.toml\"))\n        }\n    }\n}\ninclude(\":app\")\n",
            ),
            ("gradle/libs.versions.toml", CATALOG),
            (
                "gradle/tools.versions.toml",
                "[libraries]\nslf4j = \"org.slf4j:slf4j-api:2.0.0\"\nmockk = \"io.mockk:mockk:1.14.0\"\n\
                 strikt = \"io.strikt:strikt-core:0.35.0\"\n\n[bundles]\ntesting = [\"mockk\", \"strikt\"]\n\n\
                 [plugins]\ndetekt = { id = \"io.gitlab.arturbosch.detekt\", version = \"1.23.0\" }\n",
            ),
            (
                "app/build.gradle.kts",
                "plugins {\n    alias(tools.plugins.detekt)\n}\n\ndependencies {\n    implementation(libs.guava)\n    \
                 implementation(tools.slf4j)\n    testImplementation(tools.bundles.testing)\n    \
                 implementation(compose.runtime)\n}\n",
            ),
        ],
    );
    let app = GradleEcosystem.workspaces(&root).unwrap()[1].clone();
    let mut packages: Vec<(String, String, String)> = GradleEcosystem
        .packages(&app)
        .unwrap()
        .into_iter()
        .map(|p| {
            let source = match p.source {
                pkgfussel_core::Source::Catalog { catalog } => catalog,
                _ => String::new(),
            };
            (p.name, p.declared, source)
        })
        .collect();
    packages.sort();
    let tools = "tools.versions.toml".to_owned();
    assert_eq!(
        packages,
        [
            ("com.google.guava:guava".into(), "33.3.1-jre".into(), "libs.versions.toml".into()),
            ("io.gitlab.arturbosch.detekt".into(), "1.23.0".into(), String::new()),
            ("io.mockk:mockk".into(), "1.14.0".into(), tools.clone()),
            ("io.strikt:strikt-core".into(), "0.35.0".into(), tools.clone()),
            ("org.slf4j:slf4j-api".into(), "2.0.0".into(), tools),
        ]
    );

    let mut detekt = change("io.gitlab.arturbosch.detekt", "1.23.8");
    detekt.section = Section::BuildDependencies;
    let mut mockk = change("io.mockk:mockk", "1.14.5");
    mockk.section = Section::DevDependencies;
    apply(GradleEcosystem.change_steps(&root, &app, &[detekt, mockk]).unwrap());
    let tools = read(&root, "gradle/tools.versions.toml");
    assert!(tools.contains("mockk = \"io.mockk:mockk:1.14.5\""));
    assert!(tools.contains("version = \"1.23.8\""));
    assert_eq!(read(&root, "gradle/libs.versions.toml"), CATALOG);

    apply(GradleEcosystem.remove_steps(&root, &app, &["io.gitlab.arturbosch.detekt".to_owned()]).unwrap());
    assert!(!read(&root, "app/build.gradle.kts").contains("detekt"));
}

#[test]
fn builds_inside_the_build_and_convention_plugins() {
    cache();
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    let convention = "build-logic/convention/src/main/kotlin/demo.kmp.gradle.kts";
    write(
        &root,
        &[
            ("settings.gradle.kts", "pluginManagement {\n    includeBuild(\"build-logic\")\n}\ninclude(\":app\")\n"),
            ("gradle/libs.versions.toml", CATALOG),
            ("gradlew", ""),
            ("gradlew.bat", ""),
            ("app/build.gradle.kts", "plugins {\n    id(\"demo.kmp\")\n}\n"),
            (
                "build-logic/settings.gradle.kts",
                "dependencyResolutionManagement {\n    versionCatalogs {\n        create(\"libs\") {\n            \
                 from(files(\"../gradle/libs.versions.toml\"))\n        }\n    }\n}\ninclude(\":convention\")\n",
            ),
            ("build-logic/convention/build.gradle.kts", "dependencies {\n    compileOnly(libs.guava)\n}\n"),
            (
                convention,
                "plugins {\n    id(\"org.jetbrains.kotlin.multiplatform\")\n}\n\nkotlin {\n    androidTarget()\n    \
                 iosArm64()\n}\n\nval libs = the<VersionCatalogsExtension>().named(\"libs\")\n\ndependencies {\n    \
                 \"implementation\"(libs.findLibrary(\"ktor-client-core\").get())\n    \
                 \"implementation\"(\"org.demo:conv:1.0\")\n}\n",
            ),
            ("buildSrc/build.gradle.kts", "dependencies {\n    implementation(\"org.demo:tooling:2.0\")\n}\n"),
        ],
    );
    let workspaces = GradleEcosystem.workspaces(&root).unwrap();
    let paths: Vec<&str> = workspaces.iter().map(|w| w.path.as_str()).collect();
    assert_eq!(paths, [".", "app", "buildSrc", "build-logic", "build-logic/convention"]);
    let (app, build_src, logic) = (&workspaces[1], &workspaces[2], &workspaces[4]);
    let names = |w: &Workspace| {
        let mut n: Vec<(String, String)> =
            GradleEcosystem.packages(w).unwrap().into_iter().map(|p| (p.name, p.declared)).collect();
        n.sort();
        n
    };
    // The convention plugin's dependencies are the app's, its catalog lookups in the app's catalog.
    assert_eq!(
        names(app),
        [("io.ktor:ktor-client-core".into(), "3.5.1".into()), ("org.demo:conv".into(), "1.0".into())]
    );
    assert_eq!(names(build_src), [("org.demo:tooling".into(), "2.0".into())]);
    assert_eq!(names(logic), [("com.google.guava:guava".into(), "33.3.1-jre".into())]);
    let platforms: Vec<String> = GradleEcosystem.platforms(app).unwrap().into_iter().map(|p| p.name).collect();
    assert!(platforms.contains(&"android".to_owned()) && platforms.contains(&"ios".to_owned()));

    // Versions change where the convention plugin and build-logic's catalog write them.
    apply(GradleEcosystem.change_steps(&root, app, &[change("org.demo:conv", "1.1")]).unwrap());
    assert!(read(&root, convention).contains("\"implementation\"(\"org.demo:conv:1.1\")"));
    apply(GradleEcosystem.change_steps(&root, logic, &[change("com.google.guava:guava", "34.0.0-jre")]).unwrap());
    assert!(read(&root, "gradle/libs.versions.toml").contains("guava:34.0.0-jre"));
    let removed = GradleEcosystem.remove_steps(&root, app, &["org.demo:conv".to_owned()]).unwrap_err();
    assert!(removed.message.contains("convention plugin"), "{}", removed.message);

    // Gradle runs in the included build with the outer wrapper, buildSrc with the outer build.
    let run = |w: &Workspace| {
        GradleEcosystem
            .install_steps(&root, w)
            .unwrap()
            .into_iter()
            .find_map(|s| match s {
                Step::Run(c) => Some((c.cwd, c.args.last().cloned().unwrap())),
                _ => None,
            })
            .unwrap()
    };
    let at = |p: &str| root.join(p).to_string_lossy().into_owned();
    assert_eq!(run(logic), (at("build-logic"), ":convention:downloadDependencies".to_owned()));
    assert_eq!(run(build_src), (root.to_string_lossy().into_owned(), "downloadDependencies".to_owned()));
}
