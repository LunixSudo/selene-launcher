# Download sources

The version list, the selected build and the file are separate requests. An online
version list can coexist with a broken download. Selene can also show lists from
the local cache. Test the file transfer before marking a new source as working.

## Source selection

- [HTTP metadata](../crates/selene-core/src/http.rs) can try another source while
  the first one is still responding. The first valid document wins. A transient
  failure can trigger one retry over a fresh connection. Minecraft, Java and
  loader lists can reuse a saved index when all providers are unavailable or
  ask for a long retry delay.
- Ordinary requests negotiate gzip or Brotli. After a broken compressed
  response, eligible GET retries request `Accept-Encoding: identity`. Range
  requests also ask for the original bytes so offsets stay meaningful.
  The original size limits, checksums and publisher checks still apply.
  This retry never replays a profile change or a sign-in request.
- [OptiFine](../crates/selene-core/src/content/optifine.rs) reads up to 2 MiB
  of the official listing. If the connection stalls, a following Minecraft
  heading can confirm the end of a section. Only a complete page can confirm
  that a version is missing. The player still initiates the download on the site.
- [File transfers](../crates/selene-core/src/download/transfer.rs) give the
  preferred source a 650 ms head start. For a file with a known digest, a
  second source can begin if the first has yet to deliver the smaller of
  32 KiB and the file size. Two extra requests can run across all downloads,
  subject to the user's connection cap. A bandwidth cap disables overlapping
  starts. MCIM and recently failed hosts wait for the active attempts to fail.
- Only the selected stream writes to disk. If it fails verification, cancelled
  alternatives can still take over. When another source is available, a
  five-second idle limit applies to network reads through the first MiB.
  Beyond that point, the normal read timeout and range recovery take over so
  a brief pause near the end of a large file does not discard the download.
  Disk writes and the bandwidth limiter sit outside those deadlines. Progress
  counts each byte position once, even across retries.
- The Quilt release list starts with the smaller Maven index. If the index
  or the profile check takes more than 1.5 seconds, Selene asks Quilt Meta
  for the game-specific list as well. A failed copy cannot cancel a valid
  response that is still in flight. If a version record returns 403, Selene
  can verify the generated profile for the same game and loader version.
- The client fetches its asset index alongside the loader profile. Quilt's
  version record includes the loader and mappings digests missing from the
  generated profile. Shared release libraries at the official Quilt and Fabric
  repositories reuse successful publisher checksum lookups during the session.
  The cache holds up to 256 URLs, with separate entries for different versions.
  A checksum request gets three seconds per source, then up to eight seconds
  on a fresh connection after a transient failure. Loader profiles and version
  indexes fetched with `metadata_from` get four and ten seconds respectively
  for the initial requests and the retry. These limits do not apply to JARs.
- [Range recovery](../crates/selene-core/src/http/body.rs) checks the byte
  interval, length and revision. An interrupted HTTP/2 transfer of a verified
  public archive can resume on a separate HTTP/1.1 connection to the same URL.
  Small Quilt libraries and large verified files
  can use bounded ranges after an ordinary resume also breaks. A new source
  starts its own file. No partial data crosses hosts. Every eight complete
  blocks restore one retry, up to three. A stalled offset cannot earn retries.
- On Windows, [automatic Java selection](../crates/selene-core/src/game/compat.rs)
  uses Temurin or Zulu for ModLoader and pre-1.6 Forge clients. Mojang's Java 8u51
  stops on a class signer mismatch. Forge on 1.6.1 through 1.6.4 and 1.7.2 checks
  the client certificate itself and needs Mojang's runtime. The same rules apply
  to installed runtimes when updates are off. An explicit Java path wins.
- Forge on 1.13.2, 1.14.2 and 1.14.3 uses JarSplitter 1.1.0. With Java 8u51 the
  split JARs lack the extended ZIP timestamps, so the installer rejects both
  checksums. On Windows, Selene runs these profiles with Temurin or Zulu.
- On Forge 1.15 through 1.15.2, Selene uses ModLauncher 5.2.0 for the two builds
  that can hang while loading a world. Forge 1.16.3 and 1.16.4 use 8.1.3 for
  newer Java 8 updates. [The version list](../crates/selene-core/src/game/compat.rs)
  pins the size and SHA-1 of each replacement from Forge's Maven repository.
- For [LiteLoader](../crates/selene-core/src/loader/classic.rs), two requests
  to BMCLAPI can land on the same unavailable server. Selene can also try
  the NJU and USTC mirrors directly. It checks the file size and SHA-256
  for all three sources. Official-only mode skips all three.
- [LiteLoader on 1.5.2](../crates/selene-core/src/loader/classic.json) uses
  LaunchWrapper 1.12. This version sets the game folder before Minecraft starts
  its main thread. With 1.8, the client could save settings and worlds in a
  second `.minecraft` folder inside the instance.
- Classic 0.30_01c, Infdev 20100618 and Alpha through a1.1.2 expect a text list
  from `www.minecraft.net/resources/`. An empty response leaves the game silent.
  [AlphaResources](../crates/selene-core/src/loader/AlphaResources.java) answers
  that one request in the game JVM using the files in the instance. It reads
  their actual sizes so the game keeps custom sounds. The next Alpha build,
  a1.1.2_01, already knows how to read the folder on its own.
- ModLoader on 1.6.1 and 1.6.2, Forge on 1.6.2 and LiteLoader on 1.6.2 and
  1.6.4 can reload resources while the sound system is still starting.
  [SoundReload](../crates/selene-core/src/loader/SoundReload.java) waits up to
  three seconds for that worker. It leaves the log messages and game files intact.
- Forge on 1.7.2 and 1.7.10 can hit the same problem. Selene starts
  [ForgeSound](../crates/selene-core/src/loader/ForgeSound.java) after FML.
  It listens for resource reloads through the game's own Log4j on builds
  that use `2.0-beta9-fixed`.
- [Forge on 1.6.1 for Windows x64](../crates/selene-core/src/loader/classic/audio.rs)
  can crash when it starts OpenAL a second time. Selene uses the OpenAL library
  Mojang ships with Minecraft 26.4.1 for this one profile. It checks the SHA-256
  of the archive and the DLL and leaves the original game files alone.
- Temurin and Zulu archives allow eight seconds of network inactivity during
  startup, including the last source and one retry on a new connection.
  Once a MiB has arrived the usual range recovery rules apply. Automatic
  selection can move to the next provider. An explicit choice stays with
  that vendor.
- If the Adoptium index is unavailable, Selene reads the latest stable release
  from Adoptium's matching GitHub repository. The Windows HotSpot JRE must
  match the requested Java major and architecture, release tag, exact URL,
  archive size and SHA-256. A mirror never supplies the expected digest.
  An empty Adoptium list or an outstanding retry delay stops the lookup.
- Adoptium publishes exact archive sizes. The Azul metadata API has returned
  sizes rounded to hundreds of bytes for Windows JRE 8, 17, 21 and 25. For
  those rounded values only, Selene accepts a difference of up to 50 bytes
  within the package limit. The SHA-256 must still match before extraction.
- [Maven routes](../crates/selene-core/src/http/mirrors.rs) use a known digest
  before trying a third-party copy. Do not copy signed URLs, credentials or
  private headers. Keep the network services in both privacy policies in sync.
- If both Quilt Meta profiles fail, the client and the dedicated server can
  reconstruct the selected version from Quilt's Maven launcher description and
  the two publishers' library checksums. The mapping decision follows the
  [upstream cutoff](https://github.com/QuiltMC/update-quilt-meta/blob/0f443fcda7db5b8a582d59212aafcbd8080c3832/src/main/java/org/quiltmc/meta/update/util/mojang/MinecraftMeta.java)
  and the [v3 collector](https://github.com/QuiltMC/update-quilt-meta/blob/0f443fcda7db5b8a582d59212aafcbd8080c3832/src/main/java/org/quiltmc/meta/update/collector/v3/QuiltLauncherMetadataCollectorV3.java).
  Older versions need both hashed and intermediary mappings. If the release
  date is missing, Selene waits for Quilt Meta.
- The [Quilt server bootstrap](../crates/selene-core/src/server/quilt.rs) uses
  the selected Quilt Meta record and the library order of the server profile.
  Its manifest points at relative paths under `libraries/`. The JVM can
  validate the entry point with `java --dry-run -jar quilt-server-launch.jar`.

### Published checksums

[The library pins](../crates/selene-core/src/loader/libraries.sha1) fill
missing checksums for exact release URLs. A digest already supplied by a
loader profile wins. The initial list covers Quilt Loader 0.30.2 and its eight
shared libraries, plus Quilt and Fabric mappings for 1.20.1, 1.21.1 and 1.21.4.
A different URL or version still uses the publisher's ordinary lookup.

For a new entry, verify the release coordinates in the selected Quilt Meta v3
record. Get the hash of the loader or Quilt mapping from that record and
verify the JAR's size, SHA-1 and SHA-256. For other libraries, verify the JAR
against the exact official Maven URL's `.sha1` file. Never derive these values
from a backup mirror. Use lowercase SHA-1, two spaces and the full release URL,
one entry per line.

## Paper

The [PaperMC download service](https://docs.papermc.io/misc/downloads-service/)
returns both a single build and a list with commit history. Selene requests
`builds/latest` alongside the game's Java requirements. If the short response
is missing, slow, invalid or a preview, Selene checks `builds` for the highest
stable build with a server download. A version with only previews cannot be
installed as stable. The server JAR must match Paper's size and SHA-256.

## Purpur

For each build, [the official API](https://api.purpurmc.org/v2/purpur/1.21.4/latest)
supplies the build number, status and MD5. If the latest-build endpoint is
unavailable, Selene reads the build number from the version index and checks
the corresponding numbered record. Selene also requires an independent
SHA-256 before fetching a JAR from Polars or ReviveNode. An unknown build stays
on the official host. The launcher never substitutes an older build.

To update [the pins](../crates/selene-core/src/server/purpur.sha256), confirm
the project, game version, exact build, success status and MD5 with Purpur.
Verify the SHA-256 against the publisher's file or an independent, reviewed
source. The initial set comes from [this revision of nix-minecraft](https://github.com/Infinidoge/nix-minecraft/blob/5173b86d04dcc9981a23f59cad1d3711cbb0478e/pkgs/purpur-servers/lock.json).
Use one lowercase SHA-256, two spaces and the exact filename on each line. Keep
the digest independent of the mirror that will serve the file. Check both
digests on an actual download before shipping the change.

## Live checks

These opt-in tests download real files into temporary directories. The full
server test also runs the loader installers. It stops before creating a world
and leaves the Minecraft EULA untouched. The Temurin and Zulu checks target Windows.

```sh
cargo test --locked -p selene-core --lib server::install::tests::live_dedicated_installers -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib loader::quilt::maven::tests::live_quilt_maven_profiles -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib loader::quilt::tests::live_quilt_mapping_download -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib server::quilt::tests::live_server_libraries -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib download::tests::live_forge_download -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib server::paper::tests::live_paper_download -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib server::purpur::tests::live_purpur_download -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib server::purpur::tests::live_purpur_copies -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib java::tests::live_temurin_copy -- --ignored --exact --nocapture
cargo test --locked -p selene-core --lib java::tests::live_zulu_download -- --ignored --exact --nocapture
```

For a client check, use a fresh working directory with
`cargo run --locked -p selene-core --example prepare -- 1.21.4 ./game-check quilt`.
This prepares the game without launching it.
