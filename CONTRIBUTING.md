# Contributing

## Before you push

```sh
pnpm lint
pnpm check
pnpm test
pnpm build
pnpm audit --audit-level low
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Use JDK 21 or 25 to build the launcher. Cargo calls `javac` and `jar` from `JAVA_HOME/bin`,
or from `PATH` if `JAVA_HOME` is unset. The helpers for early Minecraft versions
target Java 8. Selene bundles them, so players only need the game runtime.
The two files in `src/loader/compile-only` give `javac` the LaunchWrapper
signatures that Forge 1.7 expects. Keep them out of the helper JAR. The game
loads its own copy of LaunchWrapper.

On Windows and Linux, CI checks that Selene refuses to import or recycle a world while Java
holds its `session.lock`. With Java on your PATH, run the same check locally with
`cargo test -p selene-core --lib --locked java_world_lock -- --ignored`.

CI also tests and builds the frontend, audits the entire npm lockfile, and checks the
following before packaging the launcher.

- `cargo deny check` (rules in `deny.toml`): known vulnerabilities, licenses that cannot be
  combined with the GPL, and crates from anywhere but crates.io. Run it after touching
  `Cargo.toml`; `cargo install cargo-deny --locked` installs it.
- [zizmor](https://docs.zizmor.sh/) on the workflows in `.github`.
- Dependency review compares the base and head of a pull request or the full range of a
  push. Manual runs and new refs compare against the first parent when one exists. The
  full npm and Cargo checks also run on an initial commit. Vulnerabilities at low severity
  or higher block the build, including those in development tools.

The required `ok` check passes only when every CI job succeeds. A manual Build runs CI
on the selected revision before creating the Windows and Linux packages.

The Rust version is pinned in `rust-toolchain.toml` and the Node.js version in
`.node-version`, so CI and your machine use the same ones; rustup installs the pinned
toolchain by itself.

Dependabot opens weekly pull requests for Cargo, npm, the Rust toolchain and GitHub Actions,
a week after a version comes out. Minor and patch updates come grouped; check the changelog
of a major one before merging it.

See [Download sources](docs/download-sources.md) for mirror selection, Purpur checksums
and live tests of the game, loader and Java downloads.

## Releases

Pushing a `v*` tag runs the Build workflow without caches and leaves a draft release with
the installers, `SHA256SUMS.txt`, a list of dependencies (SPDX) and a signed build
provenance statement. The notes are taken from the version's section of `CHANGELOG.md`, and
the tag must match the version in `package.json`. The draft is published by hand.

Labels are kept in `.github/labels.json`; the Labels workflow creates and updates them. The
branch and tag rules are kept in `.github/rulesets/` and imported in the repository settings.

## Branches

Work happens on `dev`, and pull requests target it. `main` holds released code only: each
release lands there as a single commit tagged with its version.

## Commits

[Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `refactor:`,
`perf:`, `docs:`, `test:`, `chore:`, `ci:`. Add a scope when it helps, e.g.
`feat(auth): refresh expired tokens`. Keep commits small and focused on one change.

## Rust

- `snake_case` for functions, variables and modules; `PascalCase` for types and traits;
  `SCREAMING_SNAKE_CASE` for constants and statics.
- File order: `use` statements (std, then external crates, then `crate::`), constants, types
  and their `impl` blocks, free functions, then `#[cfg(test)] mod tests` at the bottom.
- Return errors with `?` instead of panicking. `unwrap` and `expect` are fine in tests and for
  invariants that truly cannot fail.
- `unsafe` is denied across the workspace. The Win32 modules in `src-tauri/src`
  (`backdrop.rs`, `game_window.rs`, `gpu.rs` and `hardware.rs`) allow it, and every block
  there has a `SAFETY` comment.

## TypeScript and Svelte

- `camelCase` for variables and functions, `PascalCase` for types and components,
  `UPPER_SNAKE_CASE` for module-level constants.
- Components live in `src/lib/components/` and are named `PascalCase.svelte`. Other modules use
  `kebab-case.ts`.
- Component order: `<script lang="ts">` (imports, `$props`, `$state`, `$derived`, functions),
  then markup, then `<style>`.
- Use the CSS variables from `src/lib/styles/global.css` for colors, radii and timing.

### Catalog navigation

Test modpacks, instance content and server add-ons. Leave the first page open for a
minute, then visit Settings and go back. The list should reappear without placeholders.
Repeat after scrolling and check that the same row stays in view. After 30 seconds away,
expect fresh results. Verify installed files independently of the search results.

Try switching between providers that both return a short first page while the next
page is loading. Each list must keep loading even when both have the same number
of rows. Check for duplicate requests and retry a failed page.

## Minecraft command data

The console and the function editor share `src/lib/minecraft/data/`. Builds use the
checked-in files. Regeneration is a separate maintenance step with Python 3.10+ and
the standard library. The script processes every numeric version directory in order.
Keep the full set of releases when adding one, since later releases store differences
from earlier ones. Use `--output <directory>` to inspect a partial run elsewhere.

For Java Edition 1.13 and later, create `reports/<version>/` outside the repository.
Verify each official server JAR against its release metadata and save it as `server.jar`.
Run the matching Java runtime from that directory to generate `generated/reports/`.

- Through 1.17.1, run `java -cp server.jar net.minecraft.data.Main --reports`.
- From 1.18, run `java -DbundlerMainClass=net.minecraft.data.Main -jar server.jar --reports`.
  Keep the unpacked `versions/<version>/server-<version>.jar` alongside the reports.
- For 1.13.x add the version's `minecraft/sounds.json` from its asset index as
  `sounds.json`. Keep the 1.14 report for the potion IDs and the particle list.
  The generator excludes particles introduced in 1.14.
- From 1.21.6, include the verified `client.jar` in the same version directory. The
  generator reads entry names for waypoint styles and, from 26.3, post effects.
  Custom resource packs can provide additional names at runtime.

For 1.2.5 through 1.12.2, `scripts/legacy_commands.py` describes the pre-Brigadier syntax.
Create a separate `legacy/<version>/` directory for each release. From 1.7.2 onwards,
include its verified `client.jar`. Add `sounds.json` for 1.7.10 and each later release.
Earlier 1.7 releases share the 1.7.10 sound list. Supplemental IDs come from the
[pinned minecraft-data revision](https://github.com/PrismarineJS/minecraft-data/tree/0472b895985a7be903a86dfd8ce814c1edb8d8d2/data/pc).
The MIT notice is in `scripts/licenses/minecraft-data.txt`.

Run these commands from the repository root, adjusting the input paths as needed.

```sh
python -B scripts/minecraft-commands.py ../reports
python -B scripts/minecraft-commands.py ../legacy --legacy-data ../minecraft-data/data/pc
pnpm exec biome format --write src/lib/minecraft/data
pnpm exec vitest run src/lib/minecraft src/lib/completions
```

Check the version lists, redirects, argument parsers and registry changes against
the original reports. Add examples on both sides of any syntax change. Review
the generated lookup tables alongside the generator and tests. Keep JARs, original reports
and game assets outside Git.

The console and data pack editor share versioned identifiers and component fields.
The generator also reads the pack formats from each game archive. Early releases
keep a shared format in `pack.mcmeta`. Recent releases list the data and resource
pack versions separately in `version.json`.
Keep command branches in `commands.json` and item layouts in `components.json` so
editing a recipe does not load the command tree. For a new data pack format, test both
valid and invalid paths. Include partial keys, a cursor inside a quoted value and a
server-defined identifier where applicable.

Minecraft reports treat particle parameters and NBT as single arguments. Keep those
fields versioned in `src/lib/minecraft` and test mid-command replacements with the
cursor before an existing quote or bracket. Test line continuations and macro names
in the CodeMirror provider as well as the console.

`server/resources` indexes names from saved worlds and data packs. From 1.20.2 it can
also read macro parameters when the world's enabled pack list is available. The scan
reads up to 512 functions, 64 KiB per function and 2 MiB in total. Disabled packs and
ambiguous function signatures contribute no parameters. Only identifiers cross the
app boundary. Keep command text, substituted values and private world data out of
completion results and logs.

## Paper console

The [optional plugin](integrations/paper/) targets Java 8 bytecode. Build with
Python 3.10 or later and JDK 21. The script checks the SHA-256 of the original
Paper 1.21.4 build 232 server JAR before reading its API. It writes
`target/SeleneCompletions.jar` without redistributing Paper classes.

```sh
python -B scripts/paper-completions.py /path/to/paper-1.21.4-232.jar
pnpm tauri build --features bundled-paper
```

Use `--download` instead of a JAR path to fetch the pinned server. The Build
workflow uses this option. Without the `bundled-paper` feature, the launcher
still connects to a manually installed plugin. To add a build to
[`TESTED`](crates/selene-core/src/server/completions/bundle.rs), verify startup,
plugin suggestions, no command dispatch and shutdown on that exact Paper or Purpur
build. Use `MANUAL_ONLY` for tested experimental builds. Never infer support from
the Minecraft version alone.

IDEs and CodeQL use [the Maven project](integrations/paper/pom.xml) to resolve
the Paper 1.21.4 API and its dependencies. Check the source with
`mvn -f integrations/paper/pom.xml compile`. For distribution, use the Python
command above to build against the exact API in build 232 even if the Maven
snapshot changes.

To include the plugin in `live_paper_1_21_4` or `live_purpur_1_21_4`, set
`SELENE_TEST_PAPER_COMPLETIONS=yes` for that test only. Each test downloads Java,
the server and LuckPerms, starts a temporary server on loopback and writes `eula=true`.
Only run it if you have accepted the [Minecraft EULA](https://www.minecraft.net/eula).
The test also requires `SELENE_TEST_ACCEPT_EULA_1_21_4=yes`.

```sh
cargo test --locked -p selene-core --features bundled-paper live_paper_1_21_4 -- --ignored --nocapture
```

Keep the input and result limits consistent in `server/completions.rs` and
`SeleneCompletions.java`. The launcher gives the child process a fresh loopback
endpoint and a one-time ticket. Never log the process environment or command drafts.
Only a manual request or a per-server opt-in may send a draft. Test cancellation,
reconnection and edits while waiting for a response.

## Live backgrounds

After changing a shader, run `pnpm backdrops /path/to/chrome-or-edge` from the
repository root. This uses a temporary browser profile to render the still frames
and gallery thumbnails in `static/backdrops`. Check both themes at 900 × 580 with
motion on and off, including the fallback when WebGL is unavailable.

## Compression

Tauri embeds the frontend with Brotli in release builds. Ship the Vite output once.
Precompressing it into sibling `.br` or `.gz` files would duplicate the assets.

For downloads, keep both Brotli and gzip enabled in `reqwest`. Compare the decoded
bytes with the published size and checksum before replacing a file. If the manifest
omits the size, Selene allows up to 1 GiB per file. Maven checksum files have a
separate 4 KiB limit. Minecraft world data and ZIP-based packs keep their native formats.

## Installer

When upgrading `@tauri-apps/cli`, compare `src-tauri/nsis/installer.nsi`, `English.nsh`
and `Russian.nsh` with `crates/tauri-bundler/src/bundle/windows/nsis` in the matching
`tauri-cli-v<version>` tag. Keep the `SeleneLauncher` install folder, the editor command,
the localized privacy page and the uninstaller's data and shortcut checks. Only the
interactive checkbox may opt into deleting user data. Updates preserve instance shortcuts.
After reviewing all three files, update the CLI version on the template's first line.
`pnpm check` and `pnpm build` verify it against the installed CLI.

Edit `PRIVACY.md` and `PRIVACY.ru.md` to change the installer text.
`pnpm build` regenerates `src-tauri/nsis/privacy/` with `scripts/privacy.mjs`.

When the privacy policy changes, bump `PRIVACY_VERSION` in
`src-tauri/src/commands/privacy.rs` and in `src-tauri/nsis/hooks.nsh` (a test checks they
match). Users then accept the new version once after updating.

## Docs

Update `README.md` and the `Unreleased` section of `CHANGELOG.md` in the same commit as the
change. If the launcher starts talking to a new service or storing something new, update
both privacy policies and the installer texts too.

## Comments

Explain why, not what. If a comment restates the code, delete it.
