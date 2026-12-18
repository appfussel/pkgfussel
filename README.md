![pkgfussel](docs/banner.png)

![screenshot](docs/screenshot.png)

A desktop app to look after the dependencies of your projects: see what is installed, what is outdated and what is
vulnerable, update it, and find out what takes up all the space.

## Download

Get the latest build from [Releases](../../releases):

- **Linux:** `pkgfussel-<version>-linux-x86_64.AppImage`, make it executable and run it
- **Windows:** `pkgfussel-<version>-windows-x64-portable.zip`, unpack and start `pkgfussel.exe`

The package managers of your projects have to be installed: npm, pnpm, yarn or bun, Cargo, Composer, Maven, or
Gradle (the project's `gradlew` is enough). Windows also needs the WebView2 runtime, which comes with Windows 10 and 11.

There are no macOS builds.

## Supported projects

- **Node:** npm, pnpm, yarn and bun, with workspaces
- **Rust:** Cargo, with workspaces
- **PHP:** Composer
- **Java:** Maven with modules, Gradle with its projects, version catalogs, `buildSrc` and included builds
- **Kotlin:** Gradle like Java; Kotlin Multiplatform shows which platform each dependency is for, and new ones can be
  added for one or more platforms

## Features

- **Packages:** declared range, installed version, the newest one the range allows and the latest, coloured by patch,
  minor and major; release notes between the installed and the new version
- **Updates:** single packages or everything at once, add and remove packages, change ranges, overrides
- **Sizes:** what each package takes on its own and with everything it brings in, as a list or a treemap
- **Audit:** known vulnerabilities of everything installed, how they got in and the first version that fixes them
- **Dependency tree:** what brings in what
- **Project settings:** the package manager's config files as a form or as text, picture and colour per project,
  the JDK for Gradle
- **Console:** every command pkgfussel runs, with its output
- **Restricted mode:** a project can be read right away, but no command runs until you trust it
- **Keyboard:** every action by name with Ctrl+Shift+A or double Shift, shortcuts can be changed in the settings

## Development

The shared look and window frame come from [uifussel](https://github.com/appfussel/uifussel), installed from a tag
like any other package. To work on both at once, check it out next to this repository and run
`pnpm add uifussel@link:../uifussel`; point it back at a tag before committing here.

```sh
pnpm install
pnpm tauri dev
```

Tests: `cargo test --workspace` and `pnpm check`

After changing dependencies, run `pnpm licenses` to update `src/licenses.json`, the package list on the Info page.

The TypeScript bindings in `src/bindings.ts` come from `cargo test -p pkgfussel export_bindings`.

New release: add the version to [CHANGELOG.md](CHANGELOG.md), then push a tag like `v1.0.0`. The GitHub action builds
it and creates the release with the text from the changelog.

## Support

If you want to support my work, you can do that on [Steady](https://steady.page/de/appfussel)
or [Patreon](https://www.patreon.com/cw/appfussel).

## License

[AGPL-3.0-or-later](LICENSE).

Colors are from [Catppuccin](https://github.com/catppuccin) under the MIT License. The logos on the stickers of the
app icon are [Font Awesome](https://fontawesome.com) brand icons under CC BY 4.0; the trademarks belong to their
owners.
