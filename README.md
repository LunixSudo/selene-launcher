<p align="center"><img src="docs/brand/logo.svg" width="160" alt=""></p>

<h1 align="center">Selene Launcher</h1>

<p align="center">
  A fast, good-looking Minecraft: Java Edition launcher for licensed accounts.<br>
  <a href="https://selene.games">selene.games</a> · <a href="README.ru.md">На русском</a>
</p>

<p align="center">
  <a href="https://github.com/LunixSudo/selene-launcher/actions/workflows/build.yml"><img src="https://github.com/LunixSudo/selene-launcher/actions/workflows/build.yml/badge.svg?branch=dev" alt="Build"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="License: GPL-3.0"></a>
</p>

You need a Minecraft: Java Edition license to play: you sign in with your Microsoft account,
and there is no cracked mode.

> Early development: there is no release yet. Windows is the main target, Linux builds are new.

## Why Selene

- It runs well on old PCs. Memory, Java and its flags are picked from your RAM, processor and
  mods, the game starts on the discrete graphics card, and the launcher gets out of the way
  while you play. The default style has no blur and no endless animations.
- If a download stalls or the file fails verification, Selene tries another source
  when one is available. The [privacy policy](PRIVACY.md) lists the services it contacts.
- Modrinth and CurseForge share one catalog. Dependencies are added for you, and modpack
  updates keep the add-ons you put in yourself.
- The launcher has no servers of its own, no analytics and no ads.

## Features

### Accounts

- Microsoft sign-in, with game ownership checked on every login and several accounts at once.
- A new account picks its player name right in the launcher; the name can be changed later,
  with a check that it is free and Mojang's 30-day limit shown up front.
- Single player without a connection for an account that has signed in before.

### Game

- Every version from the first alphas to the newest snapshots, with the right Java
  downloaded for each.
- Fabric, Quilt, Forge and NeoForge. Pick an older version of Minecraft to see which
  loaders work with it. For example, 1.8.9 also has Legacy Fabric, Ornithe with Fabric
  or Quilt, and LiteLoader. On some versions you can pick Rift or Risugami's ModLoader.
- For Forge on 1.7.2, Selene asks before it installs LegacyJavaFixer. It goes in
  `mods/1.7.2` so other versions won't load it. Selene leaves disabled copies alone.
- Selene downloads the game in advance. If the connection drops and the source supports
  resuming a transfer, Selene can continue where it left off.
- Automatic memory: from 3 GB for vanilla up to 10 GB for big packs, at most half of the RAM.
  Games on Java 19 and newer keep their loaded classes and start faster the next time.
- Official mirrors and [BMCLAPI](https://bmclapidoc.bangbang93.com/) cover many game
  and loader files. Maven Central and Modrinth provide copies of selected libraries.
  Selene verifies Purpur copies against both the publisher's MD5 and a SHA-256
  bundled for that exact build. New builds without a SHA-256 use Purpur directly.
- If Mojang's Java is unavailable, Selene can install Eclipse Temurin from
  [Adoptium](https://adoptium.net/) or TUNA, or [Azul Zulu](https://www.azul.com/downloads/).
  On Windows, Selene picks Temurin or Zulu for Risugami's ModLoader and for Forge
  on Minecraft 1.5.2 and earlier, 1.13.2, 1.14.2 and 1.14.3. Forge on 1.6.1 through
  1.6.4 and 1.7.2 needs Mojang's Java 8. You can pick your own Java for each instance.
- Classic 0.30_01c, Infdev and early Alpha can play sounds even when the old
  Minecraft resource page returns an empty response. Selene builds the list
  from the sounds in the instance folder.

### Instances

- Search, sorting, groups, icons and covers, copies and desktop shortcuts drawn with the
  instance's own icon.
- Moving an instance to another game version, with its mods swapped for matching builds,
  and picking a newer or older loader build.
- Tuned Java arguments, or flags picked from a searchable list.
- Play time for each instance and in total on the home screen.

### Add-ons and modpacks

- Mods, resource packs, shaders and data packs from Modrinth and CurseForge in one tab, with
  several categories at once and required dependencies added for you.
- Selene downloads up to three files at once and installs add-ons in the order you picked
  them. Keep browsing as they download. You only need to approve a shared dependency once.
  This works in both instance and server catalogs.
- When a resource pack needs a mod, Selene checks the mods folder and tells you if you
  need to enable a disabled dependency.
- Close the window and approved downloads keep running. After a sudden shutdown, reopen
  Selene to resume the queue. Selene checks installed files and asks before adding
  new or changed dependencies. A file interrupted in transit may start over.
  Use Downloads to retry a paused queue or cancel pending items.
- Updates on the release channel you installed, a warning before turning on something made
  for another version, and a mark on two copies of one mod.
- On Forge, OptiFine installs from its official site opened inside the launcher.
- Pick a modpack version and keep your own add-ons when updating. Import and export
  `.mrpack` and CurseForge `.zip` files. Drop several archives onto the window at once.
  Each instance lists any files you need to download by hand.
  Selene can copy instances with Legacy Fabric, Ornithe, LiteLoader, Rift or ModLoader
  locally. Export to these two pack formats is unavailable for those loaders.
- In Instances, choose **From other launchers**. All available instances start selected.
  Clear the ones you want to skip, then choose **Copy**.
  Selene checks the usual folders for Minecraft Launcher, Prism Launcher, MultiMC, PolyMC,
  Lunar Client, Modrinth App, CurseForge, ATLauncher and GDLauncher. Close the game first
  and only import mods and scripts you trust. Each copy includes worlds with player progress
  and data packs, mods, settings, resource packs, shaders, screenshots and the server list.
  Profiles that share worlds get independent saves. Launcher accounts and Java installations
  stay behind. Selene compares the files with the originals. After copying, you can separately
  confirm moving an eligible standalone Prism Launcher, MultiMC, PolyMC, CurseForge or
  ATLauncher instance to the trash. Shared folders always stay in place.
- If an instance or local server name is taken, Selene adds a number such as `(2)`.
  You can see the new name in the form before you confirm.
- Find installed add-ons by name or file name with Ctrl+F.

### Playing

- Rename worlds, back them up and restore them to separate folders. In Minecraft 1.20
  and later, pick a world next to Play to open it directly.
- Join a server in one click. Run Vanilla, Fabric, Quilt, Forge, NeoForge, Paper or Purpur
  locally with a console, file editor and backups.
- Choose **Import ZIP** in **Local servers** or drop a server ZIP onto the window.
  Import one archive at a time. Selene creates a separate server with its own port.
  A Selene export includes the server software and Minecraft version in its manifest.
  For a zipped server folder, include `server.properties` and select the original
  software and version. Only import archives you trust. Mods and plugins can run
  code when you start the server. Follow the installation in **Downloads**.
- In the server console or a `.mcfunction` file, type `effect give Alex ` to see effects
  for that Minecraft version. Use the arrow keys to choose, Tab to insert and Ctrl+Space
  to reopen the list. Hints like `<seconds>` stay out of the command. In the console,
  Ctrl+Z undoes an edit or a completion and Ctrl+Y restores it.
- Completion also works inside arguments. Try `particle dust{` to choose color and scale
  on 1.20.5 or later, or `data get entity @s Inventory[0].` for the fields of the first
  item. On 1.20.2 and later the editor follows `\` line continuations and suggests macro
  parameter names from the current file. Typing an opening bracket inserts its match.
- The editor also suggests keys and values in `server.properties`, plugin descriptors
  and data pack files. In a recipe, Tab can fill in a symbol from the pattern. In an
  advancement, it follows the selected trigger and suggests criteria from the same file.
  In a loot table, choose an entry type to see its fields. Tab also works inside
  nested predicates, item modifiers and number providers.
- On Paper and Purpur 1.21.4 and later, try `paper playermobcaps ` to see player
  names or `execute run ` to see commands, including those declared by plugins.
  Running `help` or `lp help` can add more suggestions for this session. Some
  commands registered at runtime only appear when the server provides them.
- Selene installs SeleneCompletions by default on new servers running a
  [tested Paper or Purpur build](integrations/paper/), except experimental builds.
  Choose **Server suggestions** or press Ctrl+Shift+Space to share the
  text before the cursor with this server and its plugins. Enable **Auto-suggest**
  separately in each console to share while typing. Tab alone sends nothing.
  If the plugin is missing, Selene offers to install the bundled copy.
- Zoom in on screenshots, move between them with the arrow keys and copy them.
- Switch tabs in an instance and return to the same catalog search, categories and
  sort order. Selene checks the installed files again when you return.
- Results and empty folders fade in as they load. Turn off animations to see them
  immediately.
- Search the game console or filter by warnings and errors. If the game crashes, Selene
  suggests a possible cause.
- A Discord status that can be turned off.

### Skins

- Turn the animated 3D preview with the keyboard, search your saved skins and try on capes.
  Flight keeps the player close to the camera and adjusts the wings to fit the preview.

### Launcher

- On first launch, choose a look and create your first instance with or without FPS mods.
  Selene suggests the faster preset for older graphics cards. You can sign in with Microsoft
  right away or choose **Sign in later** to set up instances and try on skins before playing.
  If the version list fails to load, retry from the same screen.
- Light and dark themes, Mica and glass styles, optional live backgrounds, animations and
  click sounds, a pixel font in the style of Minecraft, and style presets of your own.
- Preview 11 live backgrounds in either theme. Adjust the hue and speed or mirror the
  scene. The launcher can show a still frame when WebGL is unavailable.
- Russian and English, plus machine translations into Ukrainian, German, Spanish, Brazilian
  Portuguese, Polish, Turkish and Chinese, picked from the system language.
- Settings saved to a file and loaded on another PC.
- Updates from GitHub Releases checked against SHA-256. Review a problem report and
  optionally include a log excerpt before opening GitHub, where you decide whether to post it.
- With `portable.txt` beside the executable, Selene keeps the library and webview data in
  the adjacent `data` folder. Each portable folder opens its own window. Sign out before
  moving it because sign-in credentials stay in the system store. Older portable builds
  shared interface preferences and editor drafts with the installed copy. Save any open
  drafts and export settings in the old copy before switching.

## Requirements

- Windows 10 or 11, 64-bit. The installer adds Microsoft Edge WebView2 if it is missing.
- Or Linux, 64-bit, with WebKitGTK 4.1.
- A Microsoft account that owns Minecraft: Java Edition. Java is downloaded by the launcher.

## Download

Official builds come only from this repository. The website [selene.games](https://selene.games)
links to the same files. Copies from other sites are not ours and may be changed.

Until the first release goes to
[GitHub Releases](https://github.com/LunixSudo/selene-launcher/releases), test builds are
attached to runs of the [Build](https://github.com/LunixSudo/selene-launcher/actions/workflows/build.yml)
workflow: a Windows installer and a portable `.zip`, and for Linux an AppImage and a `.deb`
package. The Windows installer is not signed yet, so SmartScreen may warn about it. The Linux
builds are not tested much yet and do not update themselves.

Every release comes with checksums and a signed statement that the files were built here
from the tagged commit; [SECURITY.md](SECURITY.md#checking-a-download) shows how to check them.

Data lives in `%APPDATA%\SeleneLauncher` on Windows and `~/.local/share/SeleneLauncher` on
Linux.

## Privacy

The launcher has no servers of its own and collects nothing. Your sign-in token is kept in
the system credential store and is only sent to Microsoft and Mojang. See
[PRIVACY.md](PRIVACY.md) ([на русском](PRIVACY.ru.md)) for every service the launcher talks
to and why. The installer shows the policy in the system language, and the launcher asks
again after an update that changes it.

## Building

Install Rust via rustup, JDK 21 or 25, Node.js 26, pnpm 12.30.1 and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.
Rustup reads the version from `rust-toolchain.toml`. Set `JAVA_HOME` to your JDK or put
`javac` and `jar` on your PATH.

```sh
pnpm install
pnpm tauri dev
```

Release build:

```sh
pnpm tauri build
```

Standard releases embed the value of `CURSEFORGE_API_KEY` at build time. Without it,
only Modrinth is available. Keep personal keys out of distributed builds.

For local development on Windows, leave that variable unset and add a generic
credential in Windows Credential Manager. Use `curseforge.io.github.lunixsudo.selene.dev`
as the address, `curseforge` as the user name and the API key as the password.
Run `pnpm tauri build --features local-preview` for a Windows preview. The launcher
reads the credential at startup and ignores the build-time key in this mode. Debug
builds also read the credential when the variable is unset. Restart Selene after
adding or replacing the key.

`pnpm build` also writes `static/third-party-licenses.txt` from `cargo metadata` and the
installed npm packages, which the launcher shows under Settings → Third-party licenses, and
the installer's copies of the privacy policy in `src-tauri/nsis/privacy`.

## Project layout

- `crates/selene-core`: everything that does not need a window: Mojang, Microsoft sign-in,
  Modrinth, CurseForge, instances, mods, modpacks and launching the game.
- `src-tauri`: the desktop app. Tauri commands, the account store, Discord and the
  installer in `src-tauri/nsis`.
- `src`: the interface, written in SvelteKit and Svelte 5.

## Community

- [Discord](https://discord.gg/uaDvBeM8D2): help, ideas and chat.
- [Telegram](https://t.me/selenegames): release news.
- [YouTube](https://www.youtube.com/@selene-games): videos about the launcher.

## Contributing

Bug reports and ideas are welcome under
[Issues](https://github.com/LunixSudo/selene-launcher/issues); the launcher's "Report a
problem" fills one in for you. See [CONTRIBUTING.md](CONTRIBUTING.md) for code style and
commit conventions, [SECURITY.md](SECURITY.md) for reporting a vulnerability and
[CHANGELOG.md](CHANGELOG.md) for what changed.

## License

[GPL-3.0-or-later](LICENSE). The licenses of bundled libraries and fonts ship with the
launcher and are listed in its settings.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
Minecraft is a trademark of Mojang AB.
