# Changelog

## 1.1.0

- new look, shared with gitfussel: theme, window frame and components now come from
  [uifussel](https://github.com/appfussel/uifussel), so both apps look and behave the same
- the window controls have a title bar of their own above the tabs, so the window can always be dragged
- tabs look like a browser's: separate rounded buttons, dragged to change their order, and with "Show Icon Only" a
  tab shrinks to its icon; one menu on right click has everything for a tab
- the views are icon bars at the left and right edge, with badges and, switchable in the settings, their names
  below the icons
- the Console opens from the status bar at the bottom, and so do the Project Settings
- the project's color fades from the top left corner over the toolbar and the left icon bar
- Info page next to Settings: version, license, credits and every shipped package with its license
- light theme: darker icons in the icon bars, lighter buttons and filled counts on buttons
- severity "info" is blue everywhere
- the package manager chips in the toolbar have an edge, readable on any project color
- Kotlin projects are an ecosystem of their own with their own icon: Gradle or Maven builds with a Kotlin plugin
- Patch, Minor and Major are one block without lines between them

## 1.0.0

- the keyboard reaches everything: Shift twice or Ctrl+Shift+A finds any action, Alt+1, 2 and 3 show the packages,
  sizes and audit, Ctrl+F filters the list shown; the arrows, Home and End move through the workspaces, packages,
  sizes and vulnerabilities and keep the selection in view, Enter opens a vulnerability or shows a size's package
  in the package list; every shortcut can be changed or turned off in Settings → Keyboard shortcuts
- errors and crashes go to one log file per day, kept for a week; Settings → Logs opens their folder
- open a Node project (npm, pnpm, yarn or bun) by folder, drop or recent list, one tab per project
- workspaces of npm, yarn, bun (`workspaces` in package.json) and pnpm (`pnpm-workspace.yaml`), with `!` exclusions
- packages per workspace with declared range, installed version, newest version in range and latest, coloured by
  patch, minor and major, and a warning for deprecated versions; before 1.0 the first part that is not 0 counts as
  major, so `0.4 → 0.5` and `0.0.3 → 0.0.4` are major updates and "update patch/minor" leaves them out
- every declared range says in words what it allows, e.g. `^1.2.3` "minor and patch updates", `~1.2.3` "patch
  updates only", `1.2.3` "exact version, no updates"; the tooltip and the details show the exact bounds
- the updates column shows the newest version the range allows; a newer one outside it is a warning sign next to
  it, its tooltip names the version; an exact version (in Maven and Gradle any plain one, from a catalog or BOM
  too) shows the newest version itself; the update counts of sections and scopes sit in that column
- registries from `.npmrc` of the project and of the user, scoped registries included; answers are cached, offline
  the cache is shown
- what each dependency brings in: a column with a bar (what only it needs and what it shares), and a dependency
  tree in the details
- audit: known vulnerabilities of everything installed, from each package's own registry, with severity,
  affected versions, CVSS, CWE and the way each one comes in; filters for severity, runtime or development
  and direct dependencies; an audit column in the package list names the package that has the vulnerability
- Java projects with Maven, first step: modules as workspaces, dependencies of each pom.xml by scope (test as
  development, provided, optional), versions through properties, parents and `dependencyManagement` (imported BOMs
  from the local repository too), Maven's version order and ranges like `[1.0,2.0)`, lines like `-jre` and
  `-android` kept apart; updates, details and release notes from Maven Central and the repositories the poms name,
  search on Maven Central; a dependency counts as installed once it is in the local repository `~/.m2/repository`
- changing Maven dependencies: a new version or range goes where it is written, in the dependency, in the property
  it names or in the `dependencyManagement` of a parent pom of the project; one managed by a BOM gets a version of
  its own; adding by scope and removing; only the changed bytes of pom.xml are written, so layout and comments
  stay; afterwards `mvnw` or `mvn dependency:resolve` fetches what is new, when Maven is there
- dependency tree, sizes and audit for Maven: the tree is resolved from the poms in the local repository like Maven
  does it (nearest wins, the project's management sets transitive versions, exclusions, test, provided and
  optional are not passed on); sizes are the jars; vulnerabilities come from the OSV export for Maven, with fixes
  in the same line
- Maven settings: the project's `.mvn/settings.xml` and `.mvn/maven.config` in the project settings, as a form
  (logins and mirrors field by field, e.g. `servers.company.username`) or as text; private repositories with
  logins from `<servers>` (user and password, `Authorization` or GitLab's `Private-Token` header, `${env.NAME}`
  filled in), `<mirrors>` and the repositories of active profiles, from the settings file Maven uses: the one
  `.mvn/maven.config` passes with `--settings`, else `~/.m2/settings.xml`; maven.config as options with values
  (`--settings`, `--threads`, flags like `--batch-mode`), short forms read as their long ones, its `-P` profiles
  used too
- Maven and Gradle names show the artifact first and its group after it, smaller
- Java projects with Gradle, first step: the projects the settings script includes as workspaces, dependencies of
  Kotlin and Groovy build scripts by configuration, Kotlin Multiplatform source sets like `commonMain.dependencies`
  included, each package with the platforms it is declared for (shared, Android, iOS, …), shown next to its name and
  as a filter (test ones as Test, `compileOnly` as Compile only, annotation
  processors and plugins as Build), the version catalog `gradle/libs.versions.toml` with bundles, `platform(…)`
  BOMs and Spring Boot's dependency management, `kotlin(…)` with the Kotlin plugin's version, `$variables` from
  `gradle.properties` and the scripts, dynamic versions like `2.0.+`; a dependency counts as installed once it is in
  the Gradle cache; updates, details, notes and search from the repositories of the build, Maven Central and, for
  plugins, the Gradle Plugin Portal; `gradle.properties` in the project settings
- Gradle dependencies and plugins can be changed: the version is written where it stands, in the script, the version
  catalog or its `[versions]`, a variable in a script or `gradle.properties`; what a platform manages moves with
  the platform, and one without a version gets its own; Kotlin's libraries follow the Kotlin plugin. Adding writes
  to the catalog when the build has one (a different version than the catalog's goes into the script, so other
  projects keep theirs; in Kotlin Multiplatform builds into `commonMain`, test ones into `commonTest`), removing takes the line out of the script and leaves the catalog alone; afterwards the
  wrapper or an installed Gradle resolves the project's dependencies
- Gradle projects get the dependency tree, sizes and the audit: what each dependency brings in is read from the Gradle
  cache, from Gradle's module metadata (the JVM runtime variant, Kotlin's `-jvm` modules followed) or the pom; of
  a module asked for in several versions the highest wins, platforms take part, projects of the build pass on their
  runtime dependencies and the Kotlin plugin brings the standard library; a multiplatform module counts with its
  platform part (Android's for Android projects, else the JVM's), also when the cache has only that part; sizes are
  the jars and aars in the cache; "Download missing" in the packages and sizes views lets the project's Gradle
  download every dependency (it runs the build scripts, so only in a trusted project), then everything is measured
  again;
  in a multiplatform module the add dialog asks for the platforms, Shared or one or more others, and the package
  goes in their source sets (`iosMain`, `androidMain`, `androidUnitTest` for tests, …), which are added when the
  script has none yet; the platforms and what covers what come from the script: its targets, its own
  `dependsOn` and hierarchy template, else Kotlin's default one (`ios` under `apple` under `native`), so a
  dependency also declared for a platform above shows as redundant; source sets configured in blocks
  (`val commonMain by getting { dependencies { … } }`) are read too;
  when the default Java is newer than the build's Gradle supports, Gradle runs on the newest installed JDK it
  supports (`JAVA_HOME` shows in the console), unless the build sets `org.gradle.java.home`;
  a "Java" card in the project settings picks the JDK instead: from the installed ones, or any folder;
  plugins count as installed when Gradle resolved their marker (kept in its metadata cache, not with the files)
  and has the plugin it points to;
  the download task notes what Gradle resolved for each project (the version every dependency got, and what each
  module brings in); installed versions, the tree and sizes follow it as long as the declared versions match, the
  cache otherwise; adding and changing dependencies runs the same task afterwards;
  vulnerabilities come from the same OSV export as for Maven;
  plugins are in the tree and the sizes with what they bring in, resolved apart from the project's dependencies;
  plugins applied without a version get the one `pluginManagement` in the settings gives them, and it is changed
  there; the plugins the settings apply belong to the root project;
  besides `libs`, the catalogs the settings create from files (`versionCatalogs { create("tools") { … } }`) are
  read and changed too, the source column names the catalog's file;
  `buildSrc` and the builds the settings include below the project (`includeBuild("build-logic")`) show as
  workspaces of their own, Gradle runs in them with the outer wrapper; convention plugins written as scripts
  (`src/main/kotlin/my.convention.gradle.kts`) count for the projects that apply them: their dependencies, also
  `libs.findLibrary("…")`, and their Kotlin targets, with versions changed where the plugin writes them;
  on Windows the JDKs of the vendors' installers under Program Files and `%LOCALAPPDATA%\Programs`, Scoop's and
  Android Studio's are found too
- an "Overrides" section in the package list of the root workspace: npm's and bun's `overrides` (nested ones as
  `a>b`), yarn's and bun's `resolutions`, pnpm's `overrides` in package.json and pnpm-workspace.yaml, Cargo's
  `[patch]` tables; with the installed version, updates, what they bring in and their vulnerabilities; those in
  package.json can be updated and set to any value
- the audit names the first release that fixes each vulnerability ("No fix yet" when none does) and the first one
  that fixes all of them, with an update button for direct dependencies
- Rust projects: Cargo workspaces (members, `exclude`, virtual roots), crates from `Cargo.toml` with every
  section, platform-specific ones and `workspace = true`, the versions from `Cargo.lock`, updates from the
  crates.io index, details and release notes, and `.cargo/config.toml` and `rust-toolchain.toml` in the project
  settings, which always show the config files of every ecosystem of the project
- updating, changing the range and removing crates: `cargo update --precise` sets the lockfile, a requirement that
  does not allow the new version moves with it in its own form (in the workspace root when inherited), comments in
  `Cargo.toml` stay, `cargo remove` per section and platform
- dependency tree, "brings in", sizes and audit for Rust: the tree from `Cargo.lock`, sizes of the unpacked crates
  in Cargo's registry folder, vulnerabilities from the RustSec and GitHub advisories of the OSV export for
  crates.io, downloaded whole so no crate names leave the computer; unmaintained and unsound crates show as info
- logins from `.npmrc` (`_authToken`, `_auth`, `username` and `_password`, also `${VAR}`) go to their registry only,
  so private registries like FontAwesome Pro work; a refused login says so
- details of a package: links, all versions and the release notes between the installed and the picked version, from
  the changelog the package ships (npm via jsDelivr, crates from their archive) first, then GitHub Releases and the
  changelog in the repository. GitHub is off by default and can be turned on in the settings, with an optional token
  that raises its limit
- add packages: search the registry or crates.io, pick version, kind of updates and section, then the package
  manager adds it (`npm install`, `pnpm add`, `yarn add`, `bun add`, `cargo add`); Ctrl+N or "Add" in the list
- PHP projects: packages from `composer.json` with the versions installed in `vendor`, platform requirements
  (`php`, `ext-*`) shown as such, Composer's constraints explained in words, updates, details, release notes and
  the search from Packagist; abandoned packages show a warning with the replacement
- updating, changing the constraint, adding and removing PHP packages: `composer update` to the picked version,
  a constraint that does not allow it moves along in its own form first, `composer require` and `composer remove`
- dependency tree, "brings in", sizes and audit for PHP: the tree from what Composer installed (packages that
  replace or provide another count for it), sizes of the folders in `vendor`, vulnerabilities from Packagist's
  advisory database with GHSA or CVE id, severity and the affected versions
- Composer's settings in the project settings: the `config` section of composer.json as a form or as text, written
  back without touching the rest of the file, and `auth.json` with the logins
- private Composer repositories like Private Packagist or Satis: each package comes from the first repository of
  composer.json that has it, packagist.org last or not at all; logins from `auth.json` (project and Composer's
  home), and `COMPOSER_AUTH` go to their host only; the audit asks each repository for its own packages
- `minimum-stability`, `prefer-stable` and flags like `@beta` decide which pre-releases count as updates
- install, update and remove packages with the project's package manager, also in workspaces; the range keeps its
  `^`, `~` or exact form. "Update all" for patch, minor or all updates, with a list to pick from first
- change the range of a package: pick the kind of updates, the version and a pre-release (alpha, beta, release
  candidate or any tag), see what the new range allows
- every command and its output in the console, cancellable while it runs
- restricted mode: a new project can be read but runs no package manager until it is trusted
- project settings: a picture, background and color per project, shown in the tab, the toolbar and on the start
  screen; the package manager's config files (`.npmrc`, `.yarnrc`, `.yarnrc.yml`, `bunfig.toml`,
  `pnpm-workspace.yaml`) as a form with the known settings explained, or as text; a change rewrites only its own
  line, comments stay; trust can be revoked again
- sizes: own (unpacked size from the registry) and installed (on disk with all dependencies, every file counted once,
  also with pnpm's hardlinks), as a list and as a treemap that zooms in
- updates: on Linux pkgfussel installs a new release at start and offers to restart, on Windows it shows a
  link to the download
