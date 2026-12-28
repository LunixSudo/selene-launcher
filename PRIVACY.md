# Selene Launcher Privacy Policy

December 28, 2026.

Selene Launcher is a free, open-source launcher for Minecraft: Java Edition. It has no servers of its own. If you publish a report on GitHub, the developers and anyone else can read it.

In short:

- The launcher never sees your Microsoft password.
- Your launcher data is stored locally. You choose whether to share a report.
- It connects only to the services listed below, and only when a feature needs them.
- It sends no usage statistics or analytics, displays no ads of its own and does not sell your data.

## What stays on your computer

- You sign in on a Microsoft page. The token that signs you in again is kept in the system credential store (Credential Manager on Windows, the Secret Service keyring on Linux), not in a plain file. Your player name, UUID and skin are saved in the launcher folder so the launcher can list your accounts.
- Instances, worlds, mods, saved skins, screenshots, crash reports, play time and settings live in `%APPDATA%\SeleneLauncher` (on Linux `~/.local/share/SeleneLauncher`), or next to the program in the portable version. With Java 19 and newer, each instance also gets a `classes.jsa` file that makes the next start faster. It holds only the code of the game and its mods.
- Each instance keeps its Minecraft launch counts by month and game version on this computer. Local servers, their worlds, configuration and backups are also stored here. A server you start or a plug-in you install may make its own network requests.
- Selene installs SeleneCompletions by default on new servers with tested, non-experimental builds of Paper or Purpur. You can turn this off in Settings. Installation alone shares no drafts. **Server suggestions** and Ctrl+Shift+Space immediately send the text up to the cursor to your local server, where its plugins can read it. If you turn on **Auto-suggest** for a server, this happens as you type, before you press Enter. Selene stores your choice and any pending plugin installation or activation on this device, separately for each server. Turn it off in the console before entering sensitive information. Only request suggestions from plugins you trust. Tab itself sends nothing.
- The launcher writes a log to `logs\launcher.log`. It records:
  - the launcher version and your system;
  - the models of your processor, graphics card, memory sticks and motherboard, never their serial numbers;
  - free disk space;
  - the Java arguments of each start and how long the game took to load;
  - which download sources answered and why some failed;
  - game starts, exits and errors;
  - the last lines the game printed before a crash.

  The launcher filters the home folder path and lines that look like credentials. Messages from the game and mods can still contain personal information. The launcher never uploads the log automatically.
- When you create a desktop shortcut, the instance folder records its path, the launcher it opens and a checksum. Selene uses this record to leave shortcuts you have changed alone.
- The system webview stores interface preferences, drafts from the server editor, and the cookies and cache of the OptiFine window. On Windows the installed copy uses `%LOCALAPPDATA%\io.github.lunixsudo.selene`. A portable copy uses `data\webview` in its own folder. Its drafts can include the contents of server configuration files. Check this folder before you share a copy.
- Each portable folder has a separate entry for each account in the operating system’s credential store. After moving the launcher or updating from an older portable build, you may need to sign in again.
- "Save to file" in the settings writes the look and launcher settings to a file you choose. That file holds no accounts, tokens or instances.

None of this leaves your computer, except as described below.

## What the launcher connects to

| Service | Why | What is sent |
| --- | --- | --- |
| Microsoft and Xbox Live | Signing in | Sign-in tokens |
| Mojang and Minecraft Services | Checking you own the game, downloading the game and Java, skins and capes, creating and changing your player name | Your Minecraft token, the skin you choose, the player name you type |
| PaperMC and PurpurMC | Listing and downloading Paper or Purpur builds for a local server | Minecraft version and the requested build |
| Polars (cdn.polars.cc) and ReviveNode (new-versions.revivenode.com) | Backup downloads for specific Purpur builds. Selene checks the file against the MD5 published by Purpur and a SHA-256 stored in the launcher | The name of the server file, including the game version and build number |
| Fabric, Quilt, Forge and NeoForge | Listing mod loaders and downloading their files. Selene can use official mirrors such as CreeperHost for Forge. Some builds run the Forge or NeoForge installer. For Forge on Minecraft 1.7.2, Selene asks before it downloads LegacyJavaFixer from Forge | The game version and requested files |
| Legacy Fabric (maven.legacyfabric.net), Ornithe (maven.ornithemc.net), maven.wagyourtail.xyz, Sponge (repo.spongepowered.org), GitHub and JitPack (jitpack.io) | Loader files, mappings and libraries for older clients. Selene reads the list of compatible versions locally | The requested file path, which can include a game version, loader build or commit ID |
| SourceForge (sourceforge.net), MCArchive (b2.mcarchive.net) | Early Forge and ModLoaderMP files | The file path, which may contain a version or checksum |
| Prism Launcher (files.prismlauncher.org) and MultiMC (files.multimc.org) | Copies of old Forge libraries. Prism Launcher also provides the patched Log4j files some Forge and LiteLoader builds need | The requested library path |
| Modrinth (launcher-meta.modrinth.com) and Maven Central (repo.maven.apache.org and repo1.maven.org) | Loader libraries and Log4j for older games. Selene checks the downloaded files against known checksums. Modrinth can also supply the list of Minecraft versions supported by Quilt | The requested index or library path, which may include the game or loader version |
| BMCLAPI (bmclapi2.bangbang93.com, run by bangbang93) | An alternative source for game files, Java, loaders and some version lists when official sources fail or respond slowly. For older LiteLoader builds, Selene can also contact two BMCLAPI mirrors directly at NJU (mirrors.nju.edu.cn) and USTC (mirrors.ustc.edu.cn). BMCLAPI serves each file from one of its download nodes, run by volunteers and Chinese university mirrors (CERNET), and those nodes see your IP address too. Files are checked against the official checksums whenever the launcher can get them | The address of the requested file |
| Adoptium (api.adoptium.net, run by the Eclipse Foundation), GitHub and the TUNA mirror (mirrors.tuna.tsinghua.edu.cn, Tsinghua University) | On Windows, Selene can download Eclipse Temurin for any ModLoader instance, for Forge on Minecraft 1.5.2 and earlier and on versions 1.13.2, 1.14.2 and 1.14.3, or when Mojang's Java is unavailable. The file is checked against Adoptium's SHA-256 checksum | The Java version, your system and processor type |
| Azul (api.azul.com, cdn.azul.com, Azul Systems) | On Windows, Selene can download Azul Zulu if Temurin is unavailable and Mojang's Java is unavailable or incompatible with the loader. The file is checked against Azul's SHA-256 checksum | The Java version, your system and processor type |
| Modrinth and CurseForge | The catalog, installing and updating mods and modpacks | Search queries, and checksums of installed files so the launcher can recognise them and find updates |
| MCIM (mod.mcimirror.top) | A spare copy of the Modrinth and CurseForge catalogs and mod files, used only when those sites cannot be reached. Mod files are checked against the catalog checksums, which also come from MCIM while the catalog is down. The launcher's CurseForge key is never sent there | Search queries, checksums of installed files |
| OptiFine (optifine.net) | The official OptiFine site, opened in a launcher window only when you press "Install OptiFine". Before that, the mods tab of a Forge instance reads the site's downloads page, at most once every 10 minutes, to check for a build for the game version that is not installed yet. The site and its ads work as in any browser | What any website sees: your IP address and what you click |
| GitHub Releases | Checking for and downloading launcher updates. You can turn off automatic checks in settings | The requested release or file |
| GitHub Issues | Opening a report after you review the draft | The fields shown in the preview, including a log excerpt if selected and it fits |
| Discord (the app on your computer) | The status in your Discord profile. If you turn it off in settings, the launcher does not connect to Discord at all | The instance name, the game and loader versions and when the game started, or "In the launcher" |

The launcher’s HTTP client identifies itself by the launcher name and version. Like any website, these services see your IP address and handle data under their own policies. The launcher sends them only what a feature needs.

Project pages in the catalog show icons, descriptions and galleries picked by the project authors. Those images may be hosted on other sites, which then also see your IP address when you open the page.

If Windows does not have the Microsoft Edge WebView2 Runtime, the installer downloads it from Microsoft (go.microsoft.com), because the launcher window cannot run without it. Windows 11 already includes it.

## Reporting a problem

"Report a problem" shows you a draft on this device. It includes your description, the launcher version, the operating system and hardware models. If you select an instance, the draft also shows its game version and loader. The launcher leaves the log out unless you choose to include an excerpt.

When you choose "Open on GitHub", the browser sends the fields shown in the draft to GitHub in the page URL. That URL may remain in your browser history. The report becomes public only after you submit it on GitHub.

If you selected the log, the launcher also saves a filtered copy of the current log to `%TEMP%\SeleneLauncher\selene-report.log` and shows it in the file manager. The copy stays on this device unless you attach it yourself. A long report may leave no room for an excerpt in the URL. Check the draft and any attachments for personal information before sharing them.

## The game itself

Minecraft is a Microsoft product. While you play, the game connects to Mojang and Microsoft and sends them its own data, telemetry included, under the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement). Servers you join see your player name, skin and IP address, and mods work under the rules of their authors. The launcher has no say in any of this.

## Security

- Sign-in tokens are kept only in the system credential store and never get into files or logs.
- Downloaded files are checked against the checksums their sources publish, and a file that does not match is thrown away.
- The source code is open: anyone can check what the launcher does.
- Please report a vulnerability privately, as described in the [security policy](https://github.com/LunixSudo/selene-launcher/security/policy).

## Deleting your data

- "Sign out" in the account menu removes that account's token from the credential store.
- When uninstalling, tick "Delete instances, worlds and launcher settings" to remove the installed copy’s local data, including its saved sign-ins and webview data.
- Sign out of your accounts before moving or deleting a portable copy. Deleting its folder alone leaves saved credentials in the operating system.
- Data held by Microsoft and Mojang is deleted through their own services.

## Children

The launcher collects no data about anyone, children included. Age rules for Microsoft accounts are set by Microsoft.

## Changes and contact

When this policy changes, the launcher shows the new version on its next start. New versions are published in the project repository: https://github.com/LunixSudo/selene-launcher. You can ask questions there, under Issues.

Selene Launcher is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft.
