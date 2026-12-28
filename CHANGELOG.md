# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Sign-in with a Microsoft account; the refresh token is kept in the system credential store.
- Instances with automatic Java and memory settings.
- Choose a Minecraft version to see its loaders. Older releases can also use Legacy Fabric,
  Ornithe with Fabric or Quilt, LiteLoader, Rift and Risugami's ModLoader.
- On Risugami's ModLoader, switching on one copy of a mod disables the other copy.
  Selene keeps both files so you can switch back.
- Mod, resource pack, shader and data pack catalog from Modrinth and CurseForge, with
  several categories at once, sorting, project pages and required dependencies added
  automatically. Data packs go into a chosen world.
- An "Add-ons" tab that lists everything installed, with a warning before turning on
  something made for another game version.
- Mod updates, by hand or right before the game starts, and picking any older version.
- Warnings in the mod list when a mod needs another one or conflicts with one.
- Changing an instance's game version, with a check of which mods have a matching build.
- Drop several `.mrpack` or CurseForge `.zip` files on the window, or pick them together.
  The import queue shows progress and keeps the remaining manual downloads with each pack.
- Search, sort and filter packs from Modrinth and CurseForge by game version. Choose the
  pack version to install as a new instance.
- Rename worlds, back them up and restore them to separate folders. Join a saved server
  or open a world directly from Play on game versions that support Quick Play.
- Local Vanilla, Fabric, Quilt, Forge, NeoForge, Paper and Purpur servers. Manage add-ons,
  change the server software, edit files in a separate window and create or restore backups.
- Tab completion in the server console and `.mcfunction` files follows the installed
  Minecraft version through nested commands, selectors and item components. Argument
  hints leave the input untouched. The console keeps a separate history for each server.
- Tab follows particle arguments, common item and entity tags, filtered NBT paths and
  selectors inside messages. The function editor understands line continuations and
  macro parameters. Calls to known local functions can suggest their argument names.
- Color suggestions show swatches for chat text, team colors and dyes. Completing a
  quoted value in the middle of a command preserves the surrounding fields.
- Suggestions include saved world names such as teams, objectives and functions, plus
  online players and declared plugin commands in the console. The file editor suggests
  server settings, plugin and mod metadata, data pack keys and code snippets.
- On Paper and Purpur 1.21.4 and later, command suggestions include Paper subcommands
  and plugin arguments after `execute run`, `return run` and `help`.
- The console can learn command forms from help you request during a server session.
  New servers on tested Paper and Purpur builds can include SeleneCompletions. Use
  **Server suggestions** or Ctrl+Shift+Space for one request. **Auto-suggest**
  shares the draft while typing only for servers you enable it on. The console
  offers installation or reactivation on supported builds, including an option
  to wait until the next start. You can turn off installation in General settings.
- Undo and redo for console input, including completions. The function editor pairs
  brackets and treats a completed argument with braces as a single edit.
- Version-specific suggestions for data pack tags, recipes and advancement criteria.
  Recipes use symbols from the pattern and item predicates follow the selected game version.
- The server editor completes loot tables, villager trades, predicates, item modifiers
  and number providers. It follows the server version, including the field changes in
  26.3, and suggests pack formats in `pack.mcmeta`.
- Browse screenshots with the arrow keys, zoom to actual size and copy the image.
- Filter the game console by text, warning or error. Jump to the latest messages, stop a
  hung game and get help after a crash.
- Ctrl+F searches installed add-ons and larger skin libraries. Turn the 3D preview with
  the keyboard.
- Search, sorting and groups on the home screen; copying an instance.
- Desktop shortcuts that start an instance.
- Skins page with a 3D preview, a skin library and cape selection; the player's head in the
  title bar. The character can idle, walk, run, fly with elytra or wave, and the capes sit in
  one row under it: the mouse wheel scrolls them and hovering one tries it on.
- Saving the skin the account wears now into the skin library.
- Effects in the settings, all off by default: seven live backgrounds drawn on the GPU (glowing
  rings that run through the colours, prism light rays with drifting dust, northern lights,
  liquid glass, out-of-focus lights, silky waves and a starry sky with shooting stars that fly
  in from the edge at different speeds, sometimes several at once), smooth page, card and dialog animations with a
  glowing Play button, and a soft click sound like the iOS keyboard. The settings preview each
  background as it really looks, and each instance can use the launcher's background, its own
  animated cover or any of the live ones.
- A first-start guide in three steps. It asks whether to favour looks or speed and suggests
  speed for older or built-in graphics, naming the card it found. Then it signs in with
  Microsoft, which can be skipped. Last it makes the first instance: the plain game on the
  newest version with the popular ones a click away, "More FPS" with Sodium or Embeddium and
  similar mods for the chosen loader (loaders without a build for that version are greyed
  out), a modpack from the catalog or a pack file.
- Style presets in the settings: "Faster" and "Prettier" are built in, and the current theme,
  colour, font, background and effects can be saved under a name of your own.
- A setting for the faded edges of scrolling lists, which now also cover project pages,
  dropdowns and the version dialogs.
- Discord status "Playing Selene Launcher".
- Launcher updates from GitHub Releases, checked against the SHA-256 digest GitHub publishes.
- Windows notifications, download speed and parallelism limits, custom Java path.
- A `portable.txt` beside the executable gives each portable copy its own data folder,
  webview profile and window. Refresh tokens stay in the system credential store. Save
  any open editor drafts and export settings before switching from an older shared profile.
  Sign out before moving a portable folder and sign back in at its new location.
- Light, dark, Mica and glass styles.
- Privacy policy in English and Russian, shown in the installer in the system language and
  linked from the settings. After an update that changes it, the launcher asks to accept it
  again.
- Desktop shortcuts of instances use the instance's icon and cover and follow later changes.
- Removing a project from its catalog entry, with a confirmation.
- Rounded tooltips in place of the system ones.
- A third-party licenses page in the settings, generated at build time from the Rust and npm
  packages the launcher ships.
- Single player without an internet connection for an account that has signed in before, as
  in the official launcher.
- An instance page notice when the loader has a newer recommended build or mods, resource
  packs or shaders have updates, with a checkbox for each and one button that updates them.
  A refresh button in the instance header checks again.
- Changing an instance's mod loader build, newer or older, next to its game version; the
  recommended build is marked in every list.
- An "Uninstall Selene Launcher" button at the bottom of the settings, which opens the Windows
  uninstaller. The portable version does not show it.
- Forge and NeoForge instances and modpacks. Selene shows the installer's progress on
  the instance card and suggests the recommended Forge build when one is available.
  Early Forge clients can use the original files without running an installer.
- A new or imported instance downloads its game, Java and mod loader right away when an
  account is signed in, so the first start is quick.
- Required dependencies of another kind are installed too, for example a mod that a resource
  pack or shader needs goes into `mods`.
- A "Show beta builds" switch under the mod loader build list; betas are hidden by default.
- A slow download can start a backup request after 650 ms. Selene checks the
  first 32 KiB of a large transfer for progress before choosing a source.
  It can switch sources after a stalled response or a failed integrity check.
  Large downloads keep their progress through brief pauses once the first MiB
  has arrived.
  A partial file stays separate until the replacement passes verification. Progress
  counts each byte position once, even when a mirror starts over.
- If the Maven index stalls, Selene can get the list of compatible loaders from
  Quilt Meta while the first request is still in progress.
- Quilt now requests the version record first to get library checksums. Selene
  downloads verified Quilt libraries for both clients and servers. Forge and NeoForge
  can reuse libraries that Selene fetched before running their installers.
  If setup stopped before the installer finished patching the client, Selene
  runs it again the next time you play.
  Server downloads show separate stages for the installer, libraries and installation.
- Paper starts with the latest build record. If it is unavailable or experimental,
  Selene uses the full index to find the newest stable server.
- Purpur can download a specific build from Polars or ReviveNode if Selene has
  an independent SHA-256 for it. Copies must also match Purpur's published MD5.
- The version lists and files Selene requests from alternative sources are listed
  in the privacy policy.
- The mod catalog and mod downloads fall back to MCIM, a public copy of Modrinth and
  CurseForge, when those sites cannot be reached. Mod files keep the catalog checksums, and the
  CurseForge key is never sent to the copy.
- When Mojang's Java cannot be downloaded, the launcher installs Eclipse Temurin of the same
  version from Adoptium (or its TUNA mirror), then Azul Zulu, each checked against its
  vendor's SHA-256, and only then tries Mojang's Java on BMCLAPI. A stalled start
  gets one short retry before automatic selection moves to the next provider.
  If Adoptium's package index is unavailable, Selene can locate the verified Windows
  runtime in Adoptium's official GitHub releases.
- Importing a modpack, installing from the catalog and updating add-ons show their progress
  on the instance card and the instance page, file by file. Several instances download side by
  side; only background work like fetching Java ahead of time waits for them.
- Stop asks the game to close as its window would, so it saves the world, and only kills it
  when it has not quit after 20 seconds.
- After a crash the launcher opens the instance, and the crash notice names the mod at fault
  and any enabled mods made for another game version.
- Signing in downloads the instances added before, one at a time; Play moves its instance ahead.
- The Java of the newest release and of the most played versions (1.8.9, 1.12.2, 1.16.5,
  1.20.1, 1.21.1) downloads in the background, so a new instance starts sooner.
- The player on the skins page turns smoothly, fades in once dressed and hops when clicked.
- Deleting an instance or changing its game version while its game, Java or loader is
  downloading cancels the download. Mods, resource packs and shaders can be updated meanwhile.
- Changing the game version can also update resource packs and shaders for the new version
  and starts downloading it right away.
- The game starts in the system language the first time, unless the instance or modpack
  already has its own settings.
- A pixel font in the style of Minecraft (Pixelify Sans).
- Machine translations of the interface into Ukrainian, German, Spanish, Brazilian Portuguese,
  Polish, Turkish and Simplified Chinese. The language follows the system on first start.
- The Back link in the settings and on the skins page returns to the page you came from.
- Linux builds: an AppImage and a `.deb` package. The sign-in token goes into the Secret
  Service keyring, and launcher updates come as new downloads instead of in-app.
- Settings are split into Appearance, Game, Downloads and General.
- Fullscreen and a custom window size are launcher settings and exclude each other. The game
  opens in a window while it loads and goes fullscreen once it has, so Windows no longer marks
  it as not responding.
- Instances pick Java arguments by themselves: Mojang's own settings, plus a few safe flags
  chosen for the memory given to the game and the processor's cores. Turned off, a searchable
  list of flags explains each one.
- A world without an icon shows a tile for its game mode.
- Add-on lists follow their folder: files copied in through Explorer show up on their own.
- When two copies of one mod are on, only the newest stays enabled, and enabling an older
  copy switches the newer one off.
- Installing a modpack asks which version to install. Packs already installed show as
  installed in the catalog, with buttons to update one or add another copy.
- Updating a modpack moves its add-ons to the new version and removes only those the new
  version dropped; what the player added stays, and switched-off add-ons stay off. The update
  notice offers the newer pack version, unchecked by default.
- The modpack catalog filters by game version, and catalogs load the next page before the
  end of the list.
- Review the description, system details and an optional log excerpt before opening
  a GitHub issue. Logs are off by default. If you include the excerpt, Selene saves a
  filtered copy of the full log for you to attach separately.
- The launcher log records hardware details, game starts and exits, download failures,
  interface errors and crash diagnostics. It records the number of custom JVM arguments
  and filters common credentials and home directory paths.
- An "Install OptiFine" button for Forge instances opens the official OptiFine site in a
  launcher window, and the jar downloaded there goes straight into the instance's mods.
  The button shows only for game versions OptiFine has a build for, and warns when
  Embeddium is installed.
- On laptops with two graphics cards the game runs on the faster one, with a switch in the
  settings. Windows keeps this choice for the launcher's Java only.
- Java the launcher installed is brought up to Mojang's newest build at startup, with a
  switch in the settings. Java picked by hand is never changed.
- A mod that needs another one offers to install it, and the mods tab installs every missing
  one in one go.
- Switching the garbage collector between G1 and ZGC asks first and says what it risks.
- Total play time on the home screen, with the instance played the most.
- Saving the launcher's settings to a file and loading them back, for a new PC for example.
  Accounts stay out of the file.
- A side menu behind the arrow on the left edge: sections, instances pinned from their
  context menu and reporting a problem. Pinned, it stays open next to the page.
- Search and commands in the title bar (Ctrl+K): jump to any section or instance.
- Six pixel-art covers for instances (a moonlit night, plains, the Nether, a dusk, a sky
  island and snowfall). Instances without a chosen cover get one of them.
- A list view for the home screen next to the tiles.
- Downloads in the title bar: a moon that waxes with the progress opens a list of what is
  downloading, and a start that is still downloading can be cancelled there.
- Short messages in the corner of the launcher while it is in front, such as an imported
  instance with a button to open it. They go away after five seconds and wait while the
  pointer is on them. Windows notifications are still used while the launcher is behind.

### Changed

- The catalog downloads up to three files at a time and installs add-ons in the
  order you chose. It reuses recent lookups for the same files and dependencies.
- Instance groups fold in place in both the grid and the list. Resizing the window or
  switching layouts during a fold keeps the next group in position.
- Pages and tabs slide into view, including when leaving the server catalog.
  The file tree, search and replace, version notes and server forms expand in place.
  All of these transitions respect reduced motion.
- Returning to an instance's catalog restores the query, categories and sort order.
  Selene checks the files on disk again and drops categories the provider has retired.
- Catalog results, installed add-ons, worlds, saved servers and screenshots fade in
  once the placeholders disappear. Fast loads skip the placeholders. Empty folders
  follow the same transition. Disabling motion shows the results immediately.
- The screenshot viewer keeps the selected image and zoom level when the game
  closes and new files arrive.
- Windows builds with `local-preview` use the local CurseForge credential at startup
  even when a key is present in the build environment.
- Screenshots and add-on icons fade in when the image is ready. Loading an empty
  folder no longer flashes a scrollbar or moves the text sideways.
- Lights now shows fireflies over a lake under a crescent moon. Rays and Liquid
  Glass also have new artwork. Live backgrounds have matching
  previews and still frames in both themes. Mirroring a scene keeps its animation
  in sync, and the library header stays readable over bright areas.
- The skin preview keeps the player in view during flight and blends between poses.
  Cape slots keep their place while the profile loads. Each texture fades in once ready.
- The launcher now builds with pnpm 12.30.1, Svelte 5.62 and TypeScript 7.1. Svelte components
  use declaration tags and conditional class attributes. Updated Rust dependencies include
  Tokio 1.55 and zip 9.10.
- Moved the interface to SvelteKit 3.
- A new look: a deep violet night theme and a soft lavender day theme, rounder panels and
  pill buttons, springier switches and presses. The Modern and Bold fonts are gone; Rounded,
  Pixel and System remain, and a removed choice falls back to Rounded.
- New instance tiles: the cover with the icon over its edge, the loader, version and when it
  was last played in one line. The last played instance gets a wide tile with its cover
  across it, and the Play button shows the download as a waxing moon.
- The instance page wears its cover across the top, fading out under the tabs. The name is
  larger, the loader and play time sit in pills under it, the folder, share and update
  buttons are round, and the tabs, content kinds and lists of mods, worlds and servers look
  like the rest of the new design. Add-ons without an icon show their first letter.
- The update notice on an instance page is a banner with an icon and pill buttons.
- The account menu shows each account with its head and state, and has changing the name,
  the skin page, the Microsoft account site and signing out in one place. The account button
  shows whether you are signed in, waiting for the browser or need to sign in again.
- Sign-in problems explain what happened and what to do next, with a button to try again and
  a link to xbox.com, minecraft.net or Microsoft family settings where that helps.
- Pressing Play without an account, or with a sign-in that ran out, opens the sign-in and
  starts the game once it is done.
- Large libraries, screenshot galleries and skin collections load items near the visible
  area. Returning to the library restores the search and scroll position.
- Modern versions normally reuse game files of the expected size. Legacy game resources
  that used to share hard links with the cache now have independent copies. Selene checks
  managed virtual assets and preserves custom files inside the instance.
- The version list, version files, loader profiles and the Java list are kept on disk, so a
  slow or unavailable Mojang server does not hold up starting an installed game.
- Loader profiles are saved with their library hashes, which spares a dozen requests per launch.
- The add-ons list hashes files in parallel and remembers hashes of files that did not change.
- Game and server consoles request new lines in batches and keep your place while you
  read earlier messages.
- Mods that CurseForge does not allow to download are looked up in one request.
- The installer puts the program into `%LOCALAPPDATA%\SeleneLauncher`, without a space.
- The privacy policy mentions that catalog pages load images from the sites their authors
  chose.
- New logo: an outlined cube with a cratered moon-rock top, a glowing golden crescent and a
  starry night face, with simpler drawings for 32–48 px and 16–24 px icons. Sources are in
  `docs/brand`.
- The solid style is the default, so the launcher stays light on slower PCs.
- The solid style turns blur off completely, and the launcher follows the Windows setting that
  turns animations off.
- Instance cards say "Vanilla" instead of "None" for a game without a loader, and play time
  drops "0 min" from whole hours.
- The glass and Mica previews in the settings look like a Windows wallpaper instead of a
  purple and orange gradient.
- Long mod, version and catalog lists take less work to show, and a dialog opened again no
  longer picks up the previous one's late answer.
- New instances start the game in fullscreen.
- Automatic memory gives more: 3 GB for vanilla up to 10 GB for big packs, at most half of
  the RAM (4 GB on an 8 GB PC) and always 2 GB left for the system.
- Live backgrounds draw at most 30 frames a second, fewer when the PC falls behind, and every
  endless animation stops while the launcher window is in the background.
- "Prettier" now picks Mica and the northern lights.
- The world picker beside Play follows renames and falls back to the main menu if you
  delete the selected world. The data pack destination is a separate choice.
- An imported modpack shows up in the list right away, while its files download.
- Fabric and Quilt say when they have no build for an old game version instead of reporting
  a connection error.
- The catalog no longer has a separate select mode.
- Alpha and beta versions of the game can be picked when creating an instance, and versions
  before 1.7.3 get their sounds and textures laid out the way they expect.
- Loader builds are listed newest first, and Fabric builds are no longer all marked as betas.
- Desktop shortcut icons carry an image for every size Explorer shows, so their rounded corners
  stay smooth.
- Mica and glass stay on while the launcher window is inactive, for example under a file dialog.
- The settings page uses the full window width. Scrolling areas fade out at their edges instead
  of cutting content off, and scrollbars are thin and rounded instead of the Windows ones.
- Launcher data lives in `%APPDATA%\SeleneLauncher` instead of a folder named after the app
  identifier.
- A data pack can only be added once the instance has a world, and the message says so.
- Downloads are named like `SeleneLauncher-Windows-Setup-0.1.0.exe` and
  `SeleneLauncher-Windows-Portable-0.1.0.zip`; the portable zip also carries the license.
- Version lists, loader lists and catalog pages arrive compressed: the list of Fabric builds,
  for one, is 30 times smaller to download.
- Files are checked on separate threads with a larger buffer, so checking a big instance does
  not slow down the rest of the launcher.
- A mirror that just failed is asked only after the others answer badly too.
- Blur is left out where the faded edge of a scrolling list would hide it anyway, which spares
  the graphics card on pages with many cards.
- The 3D skin model stops drawing while the launcher window is in the background.
- The launcher connects to Discord only while it shows the status there.
- Saving settings, switching accounts and changing the skin library no longer hold up the
  window for a moment.
- Games on Java 19 and newer keep the classes they loaded in a file next to the instance and
  start from it the next time. The launcher log notes how long each game took to load.
- The privacy policy starts with a short summary and now also covers the settings file, the
  classes archive, bug reports, the Discord status, what the game itself sends and how the
  launcher keeps data safe. The installer takes its text from the policy when it is built.
- The privacy policy reads more plainly and says that the installer downloads the WebView2
  runtime from Microsoft when Windows does not have it.

### Fixed

- Forge 1.7.10 can save its splash screen settings the first time you start an instance.
- Classic 0.30_01c, Infdev and Alpha up to a1.1.2 can play local sounds when the
  old resource list comes back empty. Classic uses its own folder inside the instance.
- Sound could cut out on some 1.6 builds with Forge, LiteLoader or ModLoader and
  on Forge 1.7.2 and 1.7.10. Selene lets OpenAL finish starting before the
  game reloads its resources.
- Java 8 from Mojang installs even when the server sends `Welcome.html` as a web page.
  Selene checks its size and checksum against the runtime manifest.
- Selene picks Java 8 for the loader as well as the game. On Windows, all ModLoader
  builds and Forge up to Minecraft 1.5.2 use Temurin or Zulu. Forge on 1.6.1 through 1.6.4
  and 1.7.2 stays on Mojang's Java. A Java path you set yourself still takes priority.
- A loader that supplies modern arguments no longer drops the account or classpath
  from an older Minecraft profile. Early clients keep their files inside the instance.
- Older clients use compatible Log4j libraries. Selene updates ModLauncher on Forge
  1.15 through 1.15.2 to fix a hang when joining a world, and on 1.16.3 and 1.16.4
  to support newer Java 8 updates. On 1.7.2, Selene offers to install
  LegacyJavaFixer before starting the game.
- On Windows, Selene picks a newer Java 8 for Forge 1.13.2, 1.14.2 and 1.14.3.
  This fixes the installer's checksum errors on the two JARs it creates.
- Forge 49.0.1 through 49.0.3 can now find the shared libraries on Minecraft 1.20.3
  and 1.20.4. Selene also checks the files Forge 48 creates before reusing an install.
- Resource packs now recognize required mods in the instance's mods folder.
  If a mod is disabled, Selene prompts you to enable it.
- On Windows, Selene retries saving the catalog queue when another program
  briefly locks the file.
- Instance and server catalogs stay usable during installs. Dependency checks start when
  you select an add-on. Shared files only need one confirmation per queue, and queued
  add-ons and dependencies no longer offer a second install button.
- Approved catalog downloads continue after the window closes. Selene restores
  interrupted queues on startup, checks the destination and installed files, and
  asks again if a dependency changed. Pending downloads can be cancelled in Downloads.
- The Downloads and account menus now animate correctly when no offset is specified.
- A blocked Quilt record or Purpur latest-build lookup can use the publisher's
  other metadata for the selected Minecraft version.
- OptiFine can show a build from a complete section even if the rest of the
  page stalls. An incomplete list no longer hides missing versions for ten minutes.
- Catalogs, skins and launcher updates can recover from a broken compressed
  response by asking for the original bytes. File retries keep the same checks.
- The empty instance library keeps the wallpaper visible behind the island and uses a
  soft shadow under the text for contrast.
- Server suggestions can connect even if the server takes over three minutes to start.
- Purpur 1.17 starts with Java 16, the last version that build accepts.
- On Linux, Selene now refuses to import an instance or move the original to the trash
  while Minecraft holds a lock on one of its worlds.
- Dragging across a dialog no longer selects its labels or button text.
- The server editor keeps the end of long paths visible. Detaching a file while a
  completion is pending no longer interrupts editing.

- A delayed save cannot apply an old card, memory setting or Java path to a new instance
  in the same folder. Refreshing the library during creation no longer duplicates cards.
- On Windows, long game paths and semicolons in the launcher folder no longer break
  the classpath passed to Java.
- Ctrl+F brings the catalog search box back into view after scrolling through results.
  If the browser fails to open a link, the address is available to copy.
- The server console rejects multiline or oversized pastes instead of sending a partial
  command. Opening a file brings its name into view in the editor sidebar.
- A cancelled sign-in can no longer start a game later. An action started under one
  Microsoft account cannot apply a skin or cape to the account you switch to.
- Failed launches now show the reason on the card and instance page. Retry remembers the
  chosen world or server.
- Downloads with files of unknown size wait for the last file before showing 100%.
  Interrupted transfers can resume when the source provides a matching partial response.
- A failed Java update keeps the existing runtime. A damaged native library can be
  extracted again from the cached archive.
- A failed pack download leaves the existing version playable. Pack updates preserve
  disabled add-ons, existing saves, server lists and screenshots.
- World, add-on and screenshot changes check for replaced files before editing or moving
  them to the recycle bin. Restoring a backup keeps the original world.
- Server backups include the separate Nether and End folders on older Paper layouts.
  Resetting the world checks the configured name before moving any folders.
- Server editor drafts and launcher settings finish saving before the main window closes.
  A failed save keeps the window open. The installer waits for open editors to close.
- Pressing Escape repeatedly no longer dismisses the privacy notice or a busy dialog.
  Closing a tab during a menu animation removes the menu too.

- First-time setup keeps the first instance choices and the main action visible at 900 × 580.
  Keyboard focus moves to the first choice. If versions or mod loaders fail to load, you can
  retry without restarting setup.
- The account step in first-time setup stays centered as its contents change. Keyboard
  focus follows the available action while sign-in is pending and when it ends.
- A sign-in that was removed from Windows Credential Manager now asks to sign in again
  instead of reporting that the credential store failed.
- Names of worlds, screenshots, mods and instances are checked the same way everywhere and
  may not end in a dot or space, which Windows drops, so a name like `...` cannot point at the
  folder that holds them. Only PNG files open from the screenshots tab.
- A request sent to a catalog's copy carries no credentials at all, not only no CurseForge
  key.
- If a report is too long for the GitHub link, the editor keeps the entire description
  and asks you to shorten it.
- An interrupted modpack update no longer holds up preparing the other instances, and a
  stopped one is not started again.
- After a pack update the player's own mods move along only when the game version or loader
  changed, and the update says so when they could not be moved.
- A double click on "Install OptiFine" opens one window.
- "Install OptiFine" no longer blinks when the mods list reloads, and hides once the newest
  build for the game version is in the mods folder.
- The Play button no longer shows 0% while the game starts after a finished download, and
  progress labels stay on one line.
- A second click on a mod's three-dots button closes its menu.
- Short words at the end of hints no longer drop onto a line of their own.
- A download the launcher starts on its own says "Preparing…" instead of "Starting…".
- The launcher window stays hidden until its first frame is drawn, instead of opening empty
  and filling in, and the OptiFine window waits for the site to load instead of showing
  blank first.
- Dialogs and their dimmed backdrop fade in together and rise slightly instead of scaling,
  so the backdrop no longer flashes before the dialog appears.
- The add-ons list waits for an update to finish before it reloads, instead of jumping with
  every file, and rows added later no longer play the entrance animation.
- The fade at the edges of scrolling areas grows with the scroll instead of switching on at
  once, and entrance animations only slide, so text no longer snaps sharp at their end.
- A game whose window has not appeared yet when loading ends still switches to fullscreen
  once it does.
- A skin file bigger than any skin can be is refused before it is read.
- The note that Mojang has not approved the launcher yet is gone, since it has been approved.
- The custom game window width and height fields no longer overlap.
- Hovering an instance card no longer darkens the card next to it.
- The selected instance tab is light in the dark theme instead of nearly black.
- Mods built for several loaders no longer ask for Fabric API on Forge and NeoForge.
- A failed mod update no longer deletes a file of the same name that was there before.
- Modpacks that name an old Forge build without its game version suffix, like
  11.15.1.2318 for 1.8.9, install instead of failing with a missing installer.
- Forge and NeoForge fetch the libraries of other projects, like ASM, from Maven Central
  when the loader's own Maven is slow or unreachable.
- A Modrinth pack with a file the format does not let the launcher download installs the
  rest and lists that file to get by hand, instead of failing; CurseForge's file hosts are
  allowed too.
- Picking ZGC or another collector by hand no longer stops the game from starting next to
  the built-in G1 arguments.
- The third-party licenses page shows the list instead of saying it is missing, and Back
  from it no longer loops with the settings.
- The three-dots menu opens at the pointer without moving the page or adding a scrollbar.
- The custom game window width and height fields sit together.
- The modpack catalog hides Update when the only copy is on the newest version, and Add or
  Install picks the newest version for the game version the catalog is filtered by.
- Reopening the same copy focuses its window. Independent portable copies keep their
  own windows.
- Forge progress no longer jumps from 100% back to 0% between steps.
- A resumed download starts at the percent it stopped at.
- A modpack installed while another downloads shows up in the list right away.
- Deleting an instance while its modpack imports closes the dialog instead of reporting that
  the instance is gone.
- The worlds, servers and screenshots tabs no longer reread their folders on every download
  progress update.
- The update notice checks again only when the game version or loader changes, not after every
  settings change.
- An instance folder copied by hand shows up as its own instance, and two instances created at
  once never get the same folder.
- Loading more catalog results no longer breaks when a project shifts between pages.
- CurseForge modpacks put resource packs and shaders in their own folders and honour a custom
  overrides folder.
- Two installs downloading the same file at once no longer write into each other, and failed
  downloads leave no partial files.
- A Forge or NeoForge installer that could not be checked is fetched again instead of reused.
- Clicking a shortcut of a game that is already running keeps its Stop button.
- Opening a console during output no longer loses or duplicates lines. Clearing it also
  discards pending messages from the previous view.
- Closing the window during a plain download quits the launcher instead of leaving it hidden.
- Modrinth packs with extra dependency keys import the same way every time.
- A dependency pinned to a version for another game version or loader is replaced with one that
  fits.
- A loader installed while its checksums were unreachable starts offline too.
- When Java comes from Temurin or Zulu, later launches reuse it without asking the network.
- CurseForge file lists are sorted newest first, also when they come from the mirror.
- CurseForge fingerprints are kept, so content lists no longer reread every mod.

- The current skin and capes show on the skins page: Mojang's texture links are loaded over
  HTTPS.
- Opening the launcher again while a game runs that it started shows the Stop button.
- The skins page no longer asks Mojang for the profile over and over, which made saving a
  skin or changing a cape fail. Busy answers from Minecraft Services are tried again, and
  "too many requests" gets its own message.
- The 3D model turns smoothly and fits small screens, so the capes under it stay in view.
- Live backgrounds no longer show colour streaks over Mica and the solid style, and hovering an
  instance no longer draws a square around it on some graphics cards. Over the solid style the
  rings are drawn opaque and in full precision, which removes darker rectangles around text on
  older GPUs, and the seam on their left side is gone.
- Forge build lists no longer fail when Forge's promotions file cannot be loaded.
- Loader versions, NeoForge's especially, load more reliably: a failed request is tried
  again, then the list saved last time is shown.
- Hovering buttons in the solid style is visible in the dark theme.
- A game log line that is not UTF-8 (the Windows console code page) no longer stops the log
  from being read, which could freeze the game once its output pipe filled up.
- Two downloads of the same file in one batch no longer write over each other.
- Instance ids and file names coming from the interface can no longer point outside the
  launcher's folders.
- Starting a game no longer undoes settings changed while it was installing.
- An expired or revoked sign-in now says to sign in again instead of blaming the server.
- A launcher update waits until no game is running or installing, and its errors are shown.
- Accounts and settings are written to a temporary file first, so a crash cannot leave them
  half-written.
- Loader libraries with natives for several platforms no longer replace one another.
- Dragging a link out of the window no longer drops a web shortcut on the desktop.
- The focus ring of search fields is no longer cut off at the edge of a scrolling area.
- Sign-in ignores connections to its local port that never send a request, such as a browser
  preconnecting, and answers a callback with a foreign state with an error page.
- Modpack import only downloads over HTTPS and from the hosts Modrinth allows, trying the next
  listed link when the first one is not allowed.
- Starting a second game of the same version no longer fails on natives the first one holds open.
- Server lists and the skin library are written atomically, like accounts and settings.
- Instance memory set by hand stays within what the PC has.
- Links in project descriptions and in the privacy policy open in the browser instead of inside
  the launcher, also with a middle or Ctrl click.
- Dialogs are announced by their title to screen readers.
- A slow catalog search can no longer replace the results of a newer one.
- A mod loader that could not be reached shows its error under the loader and no longer
  keeps it on screen after picking another loader or game version.
- Downloads wait a moment before trying again, skip retries for files that do not exist and
  clean up what a failed one left behind.
- Files that an antivirus holds for a moment after they are written no longer fail the
  download or the save.
- A full disk and a PC without enough free memory for the game get their own messages.
- The portable version says it needs the WebView2 runtime instead of closing silently.
- The skins page says when the PC has no WebGL for the 3D preview.
- The home screen and the settings show when instances could not be read or settings
  could not be saved.
- Updating only the loader from the instance page notice keeps the game version, and a fresh
  install no longer triggers a second update check.
- Modpack files in `client-overrides` win over the ones in `overrides`, and CurseForge packs
  use the overrides folder their manifest names.
- A saved catalog or version list is used when the server answers with broken JSON.
- The launcher stops waiting for the game's output a few seconds after the game exits.
- "Update all" downloads every new file first and only then swaps them, so a failed download
  leaves the old mods in place.
- Two Forge or NeoForge installers no longer run at the same time for one build.
- Deleting an instance while its modpack is importing cancels the import.
- Installing from the catalog reuses the dependency list from the preview instead of asking
  the servers again, and dependencies are looked up one tree level at a time in parallel.
- Modrinth and CurseForge are asked about each installed file and the Java runtime index once
  per session.
- NeoForge builds are listed from BMCLAPI when the NeoForge site cannot be reached.
- Changing the loader build or the game version while the game downloads goes on with the
  download for the new one instead of stopping it.
- A first start of versions before 1.11 sets the system language too.
- The Windows uninstaller checks the target and checksum of each registered instance
  shortcut, leaving edited shortcuts and links to other copies alone.
- The lifted instance card's shadow is no longer cut off at the edges of the list.
- Dialogs settle in from slightly larger, like iOS alerts, instead of a springy jolt.
- Background downloads use a few connections only, so version lists and the catalog stay
  quick meanwhile. Play takes over an instance's background download at full speed.
- Stop no longer waits 20 seconds for a game that has saved and then hangs.
- NeoForge no longer looks for builds for versions before 1.20.1.
- The cape row on the skins page scrolls sideways again.
- Dropdown lists stay opaque where their scrolled edges fade.
- After Stop the button says the game is saving and quitting.
- A NeoForge site that hangs instead of failing no longer keeps the build list loading.
- Removing an instance also removes its unchanged launcher shortcut.
- The font choices fit in one row.
- The cape row no longer scrolls up and down.
- Switching style presets no longer leaves the settings drawn small in the window's corner.
- Leaving the skins page frees its 3D preview at once, so going back and forth no longer
  stutters or drops the live background.
- Dialogs no longer show up whole for a moment before their opening animation on slow PCs.
- Stop closes a game that is still in its menus within a few seconds.
- Java for the newest and most played versions downloads even before signing in, and
  downloads cut short last time go on quietly after the launcher starts. While a game is
  running, background downloads use fewer connections.
- A download source that keeps the launcher waiting no longer holds everything up: after a
  second and a half the next mirror is asked as well, and the first good answer wins.
- A host that breaks off a download, sends a damaged file, a web page or nothing at all is
  skipped on the next try, which now waits longer each time.
- A `.sha1` file that turns out to be a web page no longer makes a loader download fail
  every time.
- A Forge or NeoForge install whose libraries are empty files is installed again.
- Back on the settings and skins pages walks back through every page opened before, instead
  of bouncing between the last two.
- Renaming a world also renames its folder, the way the game names folders, unless the
  folder is in use.
- Ticks for common Java flags in the instance settings: they add the flags to the arguments
  line and take them out again.
- A setting for the language a new instance starts the game in: the system's or a chosen one.
- A new account that owns the game but has no player yet is asked for a name right after
  signing in, and the account menu can change the player name, with a check that the name is
  free and the date of the next allowed change.
- The mod list marks two enabled copies of one mod, found by project or by the mod id in
  the file, so mods added by hand count too.
- Selene unpacks older Forge installers for Minecraft 1.7.2 through 1.12.2, including
  1.12.2 builds before 14.23.5.2851. Those installers need a window to run.
- Changing the player name asks once more before it goes through, as the next change is 30
  days away.
- Fullscreen games open as large as the screen and switch to fullscreen from their own
  settings, so Windows no longer flashes a small window first.
- Uninstalling with "Delete instances, worlds and launcher settings" ticked also takes the
  sign-in tokens out of the Windows credential store.
- File paths from a download mirror can no longer lead outside the launcher's folders, and a
  damaged asset list from one no longer breaks the download.
- Play can be pressed while an instance downloads in the background: the start takes the
  download over at full speed instead of waiting for it.
