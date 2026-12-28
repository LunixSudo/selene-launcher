mod classpath;
mod natives;
mod options;
mod settings;

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use jiff::{civil::date, tz::TimeZone};

use crate::rules::{self, Environment, Features};
use crate::version::{Argument, ArgumentValue, Arguments, VersionInfo};
use crate::{Error, Result};

pub use natives::extract_natives;
pub use options::LaunchRequest;
pub use settings::{set_first_language, set_option};

/// Unlock the G1 options below and any experimental flags the player added.
const UNLOCK_EXPERIMENTAL: &str = "-XX:+UnlockExperimentalVMOptions";

/// Apply the official launcher's G1 settings after unlocking experimental options.
const DEFAULT_JVM_ARGS: &[&str] = &[
    "-XX:+UseG1GC",
    "-XX:G1NewSizePercent=20",
    "-XX:G1ReservePercent=20",
    "-XX:MaxGCPauseMillis=50",
    "-XX:G1HeapRegionSize=32M",
];

#[derive(Clone)]
pub struct LaunchOptions {
    pub java: PathBuf,
    pub game_dir: PathBuf,
    pub assets_dir: PathBuf,
    /// Usually `assets_dir`. Older versions read assets by name from a separate folder.
    pub game_assets_dir: PathBuf,
    pub libraries_dir: PathBuf,
    pub versions_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub account: LaunchAccount,
    pub max_memory_mb: u32,
    pub resolution: Option<(u32, u32)>,
    pub fullscreen: bool,
    /// Server to join as soon as the game starts.
    pub server: Option<String>,
    /// Save folder to open with single-player Quick Play.
    pub world: Option<String>,
    pub extra_jvm_args: Vec<String>,
}

#[derive(Clone)]
pub struct LaunchAccount {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub xuid: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub working_dir: PathBuf,
    isolate_home: bool,
}

// The command line can contain session credentials and private JVM properties.
impl fmt::Debug for LaunchOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaunchOptions")
            .field("java", &self.java)
            .field("game_dir", &self.game_dir)
            .field("max_memory_mb", &self.max_memory_mb)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for LaunchCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaunchCommand")
            .field("program", &self.program)
            .field("working_dir", &self.working_dir)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for LaunchAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaunchAccount")
            .field("name", &self.name)
            .field("uuid", &self.uuid)
            .finish_non_exhaustive()
    }
}

impl LaunchOptions {
    fn features(&self) -> Features {
        Features {
            has_custom_resolution: Some(self.resolution.is_some()),
            has_quick_plays_support: Some(false),
            is_quick_play_singleplayer: Some(self.world.is_some() && self.server.is_none()),
            is_quick_play_multiplayer: Some(self.server.is_some()),
            ..Features::default()
        }
    }
}

impl LaunchCommand {
    pub fn to_command(&self) -> std::process::Command {
        let mut command = std::process::Command::new(&self.program);
        command.args(&self.args).current_dir(&self.working_dir);
        if self.isolate_home {
            command.env("APPDATA", &self.working_dir);
        }
        command
    }
}

/// Builds the full `java` command for an installed game version.
pub fn build_command(version: &VersionInfo, options: &LaunchOptions) -> LaunchCommand {
    let env = Environment::current(options.features());
    build_command_for(version, options, &env)
}

fn build_command_for(
    version: &VersionInfo,
    options: &LaunchOptions,
    env: &Environment,
) -> LaunchCommand {
    let mut variables = variables(version, options, env);
    let mut args = arguments(version, options, env, &variables);
    if classpath::needs_relative(options, env, &args) {
        let relative = |path| classpath::relative_to_game(path, &options.game_dir);
        let libraries = relative(&options.libraries_dir);
        let versions = relative(&options.versions_dir);
        let natives = relative(&options.natives_dir);
        variables.insert("library_directory", libraries.display().to_string());
        variables.insert("natives_directory", natives.display().to_string());
        variables.insert(
            "classpath",
            classpath::classpath(version, &libraries, &versions, env),
        );
        args = arguments(version, options, env, &variables);
    }
    LaunchCommand {
        program: options.java.clone(),
        args,
        working_dir: options.game_dir.clone(),
        isolate_home: version.asset_index.id == "pre-1.6",
    }
}

fn arguments(
    version: &VersionInfo,
    options: &LaunchOptions,
    env: &Environment,
    variables: &HashMap<&'static str, String>,
) -> Vec<String> {
    let substitute = |arg: &str| substitute(arg, variables);

    let mut args = jvm_options(options);
    if version.asset_index.id == "pre-1.6" {
        // Old clients can start writing logs before they read --gameDir.
        args.push(format!("-Duser.home={}", options.game_dir.display()));
    }

    let legacy;
    let arguments = if let Some(arguments) = &version.arguments {
        arguments
    } else {
        legacy = Arguments::legacy(version.minecraft_arguments.as_deref().unwrap_or_default());
        &legacy
    };
    args.extend(resolve(&arguments.jvm, env).map(substitute));
    if version.main_class == "net.minecraftforge.bootstrap.ForgeBootstrap"
        && crate::game::compat::needs_library_directory(&version.libraries)
        && !args
            .iter()
            .any(|arg| arg.starts_with("-DlibraryDirectory="))
    {
        args.push(substitute("-DlibraryDirectory=${library_directory}"));
    }
    args.push(version.main_class.clone());
    args.extend(resolve(&arguments.game, env).map(substitute));
    if let Some(address) = &options.server
        && !args.iter().any(|arg| arg == "--quickPlayMultiplayer")
    {
        args.extend(legacy_server_args(address));
    }
    if options.fullscreen {
        args.push("--fullscreen".into());
    }

    args
}

/// Versions before 1.20 only support `--server` and `--port`.
fn legacy_server_args(address: &str) -> Vec<String> {
    let (host, port) = match address.rsplit_once(':') {
        Some((host, port))
            if (!host.contains(':') || host.ends_with(']')) && port.parse::<u16>().is_ok() =>
        {
            (host, Some(port))
        }
        _ => (address, None),
    };
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let mut args = vec!["--server".into(), host.into()];
    if let Some(port) = port {
        args.extend(["--port".into(), port.into()]);
    }
    args
}

fn resolve<'a>(
    arguments: &'a [Argument],
    env: &'a Environment,
) -> impl Iterator<Item = &'a str> + 'a {
    arguments.iter().flat_map(move |argument| {
        let values = match argument {
            Argument::Plain(value) => std::slice::from_ref(value),
            Argument::Conditional { rules, value } if rules::allowed(rules, env) => match value {
                ArgumentValue::One(value) => std::slice::from_ref(value),
                ArgumentValue::Many(values) => values.as_slice(),
            },
            Argument::Conditional { .. } => &[],
        };
        values.iter().map(String::as_str)
    })
}

fn variables(
    version: &VersionInfo,
    options: &LaunchOptions,
    env: &Environment,
) -> HashMap<&'static str, String> {
    let account = &options.account;
    let (width, height) = options.resolution.unwrap_or((854, 480));
    let display = |path: &Path| path.display().to_string();

    HashMap::from([
        ("auth_player_name", account.name.clone()),
        ("auth_uuid", account.uuid.clone()),
        ("auth_access_token", account.access_token.clone()),
        (
            "auth_session",
            format!("token:{}:{}", account.access_token, account.uuid),
        ),
        ("auth_xuid", account.xuid.clone().unwrap_or_default()),
        ("user_type", "msa".into()),
        ("user_properties", "{}".into()),
        ("clientid", String::new()),
        ("version_name", version.id.clone()),
        ("version_type", version.kind.as_str().into()),
        ("game_directory", display(&options.game_dir)),
        ("assets_root", display(&options.assets_dir)),
        ("game_assets", display(&options.game_assets_dir)),
        ("assets_index_name", version.asset_index.id.clone()),
        ("library_directory", display(&options.libraries_dir)),
        ("natives_directory", display(&options.natives_dir)),
        (
            "classpath",
            classpath::classpath(version, &options.libraries_dir, &options.versions_dir, env),
        ),
        ("classpath_separator", classpath::separator(env).into()),
        ("launcher_name", "selene-launcher".into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()),
        ("resolution_width", width.to_string()),
        ("resolution_height", height.to_string()),
        (
            "quickPlaySingleplayer",
            options.world.clone().unwrap_or_default(),
        ),
        (
            "quickPlayMultiplayer",
            options.server.clone().unwrap_or_default(),
        ),
        ("quickPlayPath", String::new()),
        ("quickPlayRealms", String::new()),
    ])
}

/// Substitutes known placeholders like `${name}` and leaves unknown ones intact.
fn substitute(template: &str, variables: &HashMap<&'static str, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        match variables.get(&after[..end]) {
            Some(value) => out.push_str(value),
            None => out.push_str(&rest[start..start + 3 + end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Default regions for bare language codes where the language and region differ.
const LANGUAGE_REGIONS: &[(&str, &str)] = &[
    ("en", "us"),
    ("uk", "ua"),
    ("be", "by"),
    ("kk", "kz"),
    ("pt", "br"),
    ("zh", "cn"),
    ("ja", "jp"),
    ("ko", "kr"),
    ("cs", "cz"),
    ("sv", "se"),
    ("da", "dk"),
    ("el", "gr"),
    ("he", "il"),
    ("hi", "in"),
    ("vi", "vn"),
    ("et", "ee"),
    ("ka", "ge"),
    ("hy", "am"),
    ("sr", "sp"),
];

/// Converts a system locale to Minecraft's format, e.g. `ru-RU` to `ru_ru` and `de` to `de_de`.
pub fn game_language(locale: &str) -> Option<String> {
    let mut parts = locale.split(['-', '_', '.', '@']);
    let language = parts.next()?.to_ascii_lowercase();
    if language.len() != 2 || !language.bytes().all(|byte| byte.is_ascii_lowercase()) {
        return None;
    }
    // Some locales put a script such as `Hans` before the region.
    let region = parts
        .find(|part| part.len() == 2)
        .map(str::to_ascii_lowercase)
        .or_else(|| {
            LANGUAGE_REGIONS
                .iter()
                .find(|(code, _)| *code == language)
                .map(|(_, region)| (*region).to_owned())
        })
        .unwrap_or_else(|| language.clone());
    Some(format!("{language}_{region}"))
}

/// Before snapshot 16w32a (1.11), Minecraft used uppercase region codes like `ru_RU`.
fn language_for(version: &VersionInfo, language: &str) -> String {
    if version.release_time.is_some_and(|released| {
        released.to_zoned_datetime(TimeZone::UTC).date() < date(2016, 8, 10)
    }) && let Some((code, region)) = language.split_once('_')
    {
        return format!("{code}_{}", region.to_ascii_uppercase());
    }
    language.to_owned()
}

/// Accept quoted values such as -Dconfig="C:\My Game\user.json". Java is launched
/// directly, so backslashes in Windows paths are ordinary characters.
pub(crate) fn manual_args(text: &str) -> Result<Vec<String>> {
    let mut args = Vec::new();
    let mut quoted = false;
    let mut current = String::new();
    for ch in text.chars() {
        if ch == '"' {
            quoted = !quoted;
        } else if ch.is_whitespace() && !quoted {
            if !current.is_empty() {
                args.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if quoted || text.contains('\0') {
        return Err(Error::InvalidJavaArgs);
    }
    if !current.is_empty() {
        args.push(current);
    }
    Ok(args)
}

fn option_name(option: &str) -> &str {
    option.split_once('=').map_or(option, |(key, _)| key)
}

fn jvm_options(options: &LaunchOptions) -> Vec<String> {
    let extra = &options.extra_jvm_args;
    let mut args = Vec::new();
    if !extra
        .iter()
        .any(|arg| arg.starts_with("-Xmx") || arg.starts_with("-XX:MaxHeapSize="))
    {
        args.push(format!("-Xmx{}M", options.max_memory_mb));
    }
    args.push(UNLOCK_EXPERIMENTAL.to_owned());
    if !picks_other_collector(extra) {
        for &default in DEFAULT_JVM_ARGS {
            let name = option_name(default);
            if !extra.iter().any(|arg| option_name(arg) == name) {
                args.push(default.to_owned());
            }
        }
    }
    args.extend(
        extra
            .iter()
            .filter(|arg| *arg != UNLOCK_EXPERIMENTAL)
            .cloned(),
    );
    args
}

const OTHER_COLLECTORS: &[&str] = &[
    "-XX:+UseZGC",
    "-XX:+UseShenandoahGC",
    "-XX:+UseParallelGC",
    "-XX:+UseParallelOldGC",
    "-XX:+UseParNewGC",
    "-XX:+UseSerialGC",
    "-XX:+UseConcMarkSweepGC",
    "-XX:+UseEpsilonGC",
];

fn picks_other_collector(args: &[String]) -> bool {
    args.iter()
        .any(|arg| OTHER_COLLECTORS.contains(&arg.as_str()))
}

/// Shared by the bundled runtimes, including legacy Java 8.
const SAFE_JVM_ARGS: &[&str] = &[
    "-XX:+ParallelRefProcEnabled",
    "-XX:+DisableExplicitGC",
    "-XX:+PerfDisableSharedMem",
];

/// G1 can reclaim old memory in smaller steps. Only enable this with enough spare memory and CPU
/// cores.
const ROOMY_JVM_ARGS: &[&str] = &[
    "-XX:G1HeapWastePercent=5",
    "-XX:G1MixedGCCountTarget=4",
    "-XX:G1MixedGCLiveThresholdPercent=90",
];

/// Java 19 and newer can save loaded classes to a file and map it on the next launch. Rebuild the
/// archive when the game files change.
const CLASS_ARCHIVE_MIN_JAVA: u32 = 19;

const ROOMY_MEMORY_MB: u32 = 6144;
const ROOMY_CORES: usize = 4;

/// JVM arguments based on the game's memory limit and the CPU.
pub fn tuned_jvm_args(max_memory_mb: u32, cores: usize) -> Vec<String> {
    let mut args = SAFE_JVM_ARGS.to_vec();
    if max_memory_mb >= ROOMY_MEMORY_MB && cores >= ROOMY_CORES {
        args.extend(ROOMY_JVM_ARGS);
    }
    args.into_iter().map(str::to_owned).collect()
}

/// JVM arguments for saving loaded classes in `archive` on supported Java versions.
pub fn class_archive_args(java_major: u32, archive: &Path) -> Vec<String> {
    if java_major < CLASS_ARCHIVE_MIN_JAVA {
        return Vec::new();
    }
    vec![
        "-XX:+AutoCreateSharedArchive".to_owned(),
        format!("-XX:SharedArchiveFile={}", archive.display()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_classes_from_java_19() {
        let archive = Path::new("classes.jsa");
        assert_eq!(class_archive_args(17, archive), Vec::<String>::new());
        assert_eq!(
            class_archive_args(21, archive),
            [
                "-XX:+AutoCreateSharedArchive",
                "-XX:SharedArchiveFile=classes.jsa"
            ]
        );
    }

    #[test]
    fn preserves_quoted_paths_and_custom_options_without_duplicate_defaults() {
        let mut settings = options();
        settings.extra_jvm_args = manual_args(
            r#"-Dconfig="C:\My  Game\user.json" -Xmx3G -XX:+UseG1GC -XX:MaxGCPauseMillis=90 -XX:+UnlockExperimentalVMOptions"#,
        ).unwrap();
        let args = jvm_options(&settings);
        assert!(args.contains(&r"-Dconfig=C:\My  Game\user.json".to_owned()));
        for value in [
            "-Xmx3G",
            "-XX:+UseG1GC",
            "-XX:MaxGCPauseMillis=90",
            UNLOCK_EXPERIMENTAL,
        ] {
            assert_eq!(args.iter().filter(|arg| *arg == value).count(), 1);
        }
        assert!(
            !args
                .iter()
                .any(|arg| arg == "-Xmx4096M" || arg == "-XX:MaxGCPauseMillis=50")
        );
        assert!(matches!(
            manual_args("-Darg=\"oops"),
            Err(Error::InvalidJavaArgs)
        ));
    }

    #[test]
    fn leaves_g1_out_for_another_collector() {
        let args = |list: &[&str]| list.iter().map(|&arg| arg.to_owned()).collect::<Vec<_>>();
        assert!(picks_other_collector(&args(&["-XX:+UseZGC"])));
        assert!(picks_other_collector(&args(&["-XX:+UseShenandoahGC"])));
        assert!(!picks_other_collector(&args(&[
            "-XX:+UseG1GC",
            "-XX:+DisableExplicitGC"
        ])));
        assert!(!picks_other_collector(&args(&[
            "-XX:+UseStringDeduplication",
            "-XX:+UseMaximumCompactionOnSystemGC"
        ])));
    }

    #[test]
    fn tunes_more_only_with_room_to_spare() {
        assert_eq!(tuned_jvm_args(3072, 2), SAFE_JVM_ARGS);
        assert_eq!(tuned_jvm_args(8192, 2), SAFE_JVM_ARGS);
        assert_eq!(
            tuned_jvm_args(8192, 8).len(),
            SAFE_JVM_ARGS.len() + ROOMY_JVM_ARGS.len()
        );
    }

    #[test]
    fn sets_one_option_and_keeps_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        set_option(dir.path(), "fullscreen", "true").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("options.txt")).unwrap(),
            "fullscreen:true\n"
        );
        std::fs::write(
            dir.path().join("options.txt"),
            "version:3953\nfullscreen:false\nlang:ru_ru\n",
        )
        .unwrap();
        set_option(dir.path(), "fullscreen", "true").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("options.txt")).unwrap(),
            "version:3953\nfullscreen:true\nlang:ru_ru\n"
        );
    }

    #[test]
    fn maps_system_locales_to_game_languages() {
        assert_eq!(game_language("ru-RU").as_deref(), Some("ru_ru"));
        assert_eq!(game_language("de").as_deref(), Some("de_de"));
        assert_eq!(game_language("uk").as_deref(), Some("uk_ua"));
        assert_eq!(game_language("zh-Hans-CN").as_deref(), Some("zh_cn"));
        assert_eq!(game_language("en_GB.UTF-8").as_deref(), Some("en_gb"));
        assert_eq!(game_language("C"), None);
    }

    #[test]
    fn spells_old_regions_in_capitals() {
        let mut version: VersionInfo = serde_json::from_str(MODERN).unwrap();
        version.release_time = Some("2015-12-09T00:00:00Z".parse().unwrap());
        assert_eq!(language_for(&version, "ru_ru"), "ru_RU");
        version.release_time = Some("2016-08-10T03:00:00+03:00".parse().unwrap());
        assert_eq!(language_for(&version, "ru_ru"), "ru_ru");
    }

    const MODERN: &str = r#"{
        "id": "1.21.10",
        "type": "release",
        "mainClass": "net.minecraft.client.main.Main",
        "assetIndex": { "id": "27", "sha1": "a", "size": 1, "totalSize": 1, "url": "https://example.com" },
        "downloads": { "client": { "sha1": "c", "size": 1, "url": "https://example.com" } },
        "arguments": {
            "game": [
                "--username", "${auth_player_name}",
                "--version", "${version_name}",
                { "rules": [{ "action": "allow", "features": { "has_custom_resolution": true } }],
                  "value": ["--width", "${resolution_width}", "--height", "${resolution_height}"] },
                { "rules": [{ "action": "allow", "features": { "is_quick_play_singleplayer": true } }],
                  "value": ["--quickPlaySingleplayer", "${quickPlaySingleplayer}"] },
                { "rules": [{ "action": "allow", "features": { "is_quick_play_multiplayer": true } }],
                  "value": ["--quickPlayMultiplayer", "${quickPlayMultiplayer}"] }
            ],
            "jvm": [
                { "rules": [{ "action": "allow", "os": { "name": "osx" } }], "value": "-XstartOnFirstThread" },
                "-Djava.library.path=${natives_directory}",
                "-cp", "${classpath}"
            ]
        },
        "libraries": [
            { "name": "a:a:1", "downloads": { "artifact": { "path": "a/a-1.jar", "sha1": "1", "size": 1, "url": "https://example.com" } } },
            { "name": "a:a:1", "downloads": { "artifact": { "path": "a/a-1.jar", "sha1": "1", "size": 1, "url": "https://example.com" } } }
        ]
    }"#;

    const LEGACY: &str = r#"{
        "id": "1.8.9",
        "type": "release",
        "mainClass": "net.minecraft.client.main.Main",
        "minecraftArguments": "--username ${auth_player_name} --session ${auth_session} --userType ${user_type}",
        "assetIndex": { "id": "1.8", "sha1": "a", "size": 1, "totalSize": 1, "url": "https://example.com" },
        "downloads": { "client": { "sha1": "c", "size": 1, "url": "https://example.com" } }
    }"#;

    fn options() -> LaunchOptions {
        LaunchOptions {
            java: PathBuf::from("java"),
            game_dir: PathBuf::from("game"),
            assets_dir: PathBuf::from("assets"),
            game_assets_dir: PathBuf::from("assets"),
            libraries_dir: PathBuf::from("libraries"),
            versions_dir: PathBuf::from("versions"),
            natives_dir: PathBuf::from("natives"),
            account: LaunchAccount {
                name: "Steve".into(),
                uuid: "uuid".into(),
                access_token: "token".into(),
                xuid: None,
            },
            max_memory_mb: 4096,
            resolution: None,
            fullscreen: false,
            server: None,
            world: None,
            extra_jvm_args: Vec::new(),
        }
    }

    fn windows(options: &LaunchOptions) -> Environment {
        Environment {
            os: "windows",
            arch: "x86_64",
            features: options.features(),
        }
    }

    fn command(json: &str, options: &LaunchOptions) -> Vec<String> {
        let version: VersionInfo = serde_json::from_str(json).unwrap();
        build_command_for(&version, options, &windows(options)).args
    }

    #[test]
    fn substitutes_known_variables_only() {
        let variables = HashMap::from([("name", "Steve".to_string())]);

        assert_eq!(substitute("${name}!", &variables), "Steve!");
        assert_eq!(substitute("${other}", &variables), "${other}");
        assert_eq!(substitute("a ${name", &variables), "a ${name");
    }

    #[test]
    fn command_debug_output_omits_session_arguments() {
        let version = serde_json::from_str(LEGACY).unwrap();
        let mut options = options();
        options.extra_jvm_args.push("-Dprivate=example".into());
        let launch = build_command(&version, &options);
        assert!(!format!("{options:?}").contains("-Dprivate"));
        assert!(
            launch
                .args
                .iter()
                .any(|arg| arg.contains("token:token:uuid"))
        );
        assert!(!format!("{launch:?}").contains("token:token:uuid"));
    }

    #[tokio::test]
    async fn uses_instance_overrides_without_applying_bundled_java_flags() {
        use crate::game::{GameDirs, Installed};
        use crate::instance::{Instance, Instances};
        use crate::version::JavaVersion;

        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path().join("game"));
        let instances = Instances::new(root.path().join("instances"));
        let mut instance = instances.create("test", "1.21.10", None).await.unwrap();
        let mut version: VersionInfo = serde_json::from_str(MODERN).unwrap();
        version.java_version = Some(JavaVersion {
            component: "java21".into(),
            major_version: 21,
        });
        let installed = Installed {
            version,
            java: dirs.runtimes().join("java"),
            asset_index: serde_json::from_str(r#"{"objects":{}}"#).unwrap(),
        };
        let request = || LaunchRequest {
            account: options().account,
            server: Some("example.org".into()),
            world: Some("missing".into()),
            resolution: Some((1024, 768)),
            total_memory_mb: 8192,
            cores: 4,
        };
        let resolve = async |game: &Instance| {
            LaunchOptions::for_instance(&dirs, &instances, game, &installed, request()).await
        };
        let bundled = resolve(&instance).await.unwrap();
        assert_eq!(bundled.java, installed.java);
        assert_eq!(bundled.max_memory_mb, 3072);
        assert_eq!(bundled.world, None);
        assert!(
            bundled
                .extra_jvm_args
                .iter()
                .any(|arg| arg.starts_with("-XX:SharedArchiveFile="))
        );

        let custom = root.path().join("my-java");
        instance.java_path = Some(custom.clone());
        assert!(matches!(
            resolve(&instance).await,
            Err(Error::JavaNotFound(_))
        ));
        std::fs::write(&custom, b"java").unwrap();
        instance.max_memory_mb = Some(5120);
        let manual = resolve(&instance).await.unwrap();
        assert_eq!(manual.java, custom);
        assert_eq!(manual.max_memory_mb, 5120);
        assert_eq!(manual.extra_jvm_args, tuned_jvm_args(5120, 4));
        instance.auto_java_args = false;
        instance.java_args = " -Dtest=1   -Dtest2=2 ".into();
        assert_eq!(
            resolve(&instance).await.unwrap().extra_jvm_args,
            ["-Dtest=1", "-Dtest2=2"]
        );
    }

    #[test]
    fn builds_modern_command() {
        let args = command(MODERN, &options());
        let separator = std::path::MAIN_SEPARATOR;

        assert_eq!(args[0], "-Xmx4096M");
        assert!(!args.contains(&"-XstartOnFirstThread".into()));
        let classpath = &args[args.iter().position(|arg| arg == "-cp").unwrap() + 1];
        assert_eq!(
            *classpath,
            format!(
                "libraries{separator}a/a-1.jar;versions{separator}1.21.10{separator}1.21.10.jar"
            )
        );
        let main = args
            .iter()
            .position(|arg| arg == "net.minecraft.client.main.Main")
            .unwrap();
        assert_eq!(
            args[main + 1..],
            ["--username", "Steve", "--version", "1.21.10"]
        );
    }

    #[test]
    fn early_forge_49_needs_the_shared_library_directory() {
        let options = options();
        let env = windows(&options);
        let mut version: VersionInfo = serde_json::from_str(MODERN).unwrap();
        version.main_class = "net.minecraftforge.bootstrap.ForgeBootstrap".into();
        let directories = |version: &VersionInfo| {
            build_command_for(version, &options, &env)
                .args
                .iter()
                .take_while(|arg| **arg != version.main_class)
                .filter_map(|arg| arg.strip_prefix("-DlibraryDirectory="))
                .map(PathBuf::from)
                .collect::<Vec<_>>()
        };
        for build in ["1.20.3-49.0.1", "1.20.3-49.0.2", "1.20.4-49.0.3"] {
            version.libraries[0].name = format!("net.minecraftforge:fmlloader:{build}");
            assert_eq!(
                directories(&version),
                std::slice::from_ref(&options.libraries_dir),
                "{build}"
            );
        }
        version.libraries[0].name = "net.minecraftforge:fmlloader:1.20.4-49.0.4".into();
        assert_eq!(directories(&version), [] as [PathBuf; 0]);
        version.libraries[0].name = "net.minecraftforge:fmlloader:1.20.3-49.0.2".into();
        version
            .arguments
            .as_mut()
            .unwrap()
            .jvm
            .push(Argument::Plain(
                "-DlibraryDirectory=custom libraries".into(),
            ));
        assert_eq!(directories(&version), [PathBuf::from("custom libraries")]);
    }

    #[test]
    fn portable_root_can_contain_the_windows_list_separator() {
        let mut options = options();
        let root = tempfile::Builder::new()
            .prefix("Selene; Копия ")
            .tempdir()
            .unwrap();
        let data = root.path();
        options.game_dir = data.join("instances/home/minecraft");
        options.libraries_dir = data.join("game/libraries");
        options.versions_dir = data.join("game/versions");
        options.natives_dir = data.join("game/natives");
        let mut version: VersionInfo = serde_json::from_str(MODERN).unwrap();
        version.arguments.as_mut().unwrap().jvm.extend([
            Argument::Plain("-p".into()),
            Argument::Plain("${library_directory}/launch.jar${classpath_separator}${library_directory}/mods.jar".into()),
        ]);
        let command = build_command_for(&version, &options, &windows(&options));
        assert_eq!(command.working_dir, options.game_dir);
        for flag in ["-cp", "-p"] {
            let paths = command
                .args
                .windows(2)
                .find(|args| args[0] == flag)
                .unwrap();
            let entries: Vec<_> = paths[1].split(';').collect();
            assert_eq!(entries.len(), 2);
            assert!(
                entries
                    .iter()
                    .all(|path| Path::new(path).starts_with("../../../game"))
            );
        }
        let natives = command
            .args
            .iter()
            .find_map(|value| value.strip_prefix("-Djava.library.path="))
            .unwrap();
        assert_eq!(Path::new(natives), Path::new("../../../game/natives"));
    }

    #[test]
    fn long_commands_shorten_only_the_shared_java_paths() {
        let mut options = options();
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("Test ".repeat(30).trim());
        options.game_dir = data.join("instances/base/minecraft");
        options.libraries_dir = data.join("game/libraries");
        options.versions_dir = data.join("game/versions");
        options.extra_jvm_args = vec![format!("-Dcustom={}", data.display())];
        let mut version: VersionInfo = serde_json::from_str(MODERN).unwrap();
        let base = version.libraries[0].clone();
        for index in 0..180 {
            let mut item = base.clone();
            item.downloads.artifact.as_mut().unwrap().path =
                Some(format!("org/modules/{index}/test.jar"));
            version.libraries.push(item);
        }
        let cmd = build_command_for(&version, &options, &windows(&options));
        assert!(cmd.args.contains(&options.extra_jvm_args[0]));
        assert!(
            cmd.args
                .iter()
                .map(|arg| arg.encode_utf16().count() + 3)
                .sum::<usize>()
                < 32_767
        );
        let cp = cmd.args.windows(2).find(|pair| pair[0] == "-cp").unwrap();
        assert_eq!(cp[1].split(';').count(), 182);
    }

    #[test]
    fn legacy_join_keeps_ipv6_addresses_intact() {
        for server in ["2001:db8::23", "[2001:db8::23]"] {
            assert_eq!(legacy_server_args(server), ["--server", "2001:db8::23"]);
        }
        assert_eq!(
            legacy_server_args("[::1]:25570"),
            ["--server", "::1", "--port", "25570"]
        );
    }

    #[test]
    fn changing_fullscreen_preserves_unrelated_options_and_line_endings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.txt");
        let old = "lang:ru_ru\r\nfullscreen:false\r\nkey:custom:binding";
        std::fs::write(&path, old).unwrap();
        set_option(dir.path(), "fullscreen", "true").unwrap();
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            old.replace("false", "true")
        );
    }

    #[test]
    fn joins_servers_on_old_versions() {
        let mut options = options();
        options.server = Some("mc.example.com:25570".into());
        let args = command(LEGACY, &options);

        assert_eq!(
            &args[args.len() - 4..],
            ["--server", "mc.example.com", "--port", "25570"]
        );
    }

    #[test]
    fn asks_for_fullscreen() {
        let mut options = options();
        options.fullscreen = true;

        assert_eq!(command(MODERN, &options).last().unwrap(), "--fullscreen");
    }

    #[test]
    fn adds_optional_arguments_when_enabled() {
        let mut options = options();
        options.resolution = Some((1280, 720));
        options.server = Some("mc.example.com".into());
        let args = command(MODERN, &options);

        let tail = &args[args.len() - 6..];
        assert_eq!(
            tail,
            [
                "--width",
                "1280",
                "--height",
                "720",
                "--quickPlayMultiplayer",
                "mc.example.com"
            ]
        );
    }

    #[test]
    fn quick_plays_the_selected_world_folder() {
        let mut options = options();
        options.world = Some("Мой Мир".into());
        let args = command(MODERN, &options);

        assert_eq!(
            &args[args.len() - 2..],
            ["--quickPlaySingleplayer", "Мой Мир"]
        );
    }

    #[test]
    fn legacy_world_selection_starts_at_the_game_menu() {
        let mut options = options();
        let ordinary_start = command(LEGACY, &options);
        options.world = Some("Island".into());

        assert_eq!(command(LEGACY, &options), ordinary_start);
    }

    #[test]
    fn old_clients_write_their_logs_inside_the_instance() {
        let mut game: VersionInfo = serde_json::from_str(LEGACY).unwrap();
        let options = options();
        let modern = build_command(&game, &options);
        assert!(
            modern
                .to_command()
                .get_envs()
                .all(|(key, _)| key != "APPDATA")
        );
        game.asset_index.id = "pre-1.6".into();
        let client = build_command(&game, &options);
        assert!(
            client
                .args
                .contains(&format!("-Duser.home={}", options.game_dir.display()))
        );
        assert!(
            client
                .to_command()
                .get_envs()
                .any(|(key, dir)| key == "APPDATA" && dir == Some(options.game_dir.as_os_str()))
        );
    }

    #[test]
    fn loader_arguments_keep_the_legacy_classpath_and_account() {
        let version: VersionInfo = serde_json::from_str(LEGACY).unwrap();
        let patch: crate::loader::VersionPatch = serde_json::from_str(
            r#"{
            "inheritsFrom": "1.8.9",
            "mainClass": "net.minecraft.launchwrapper.Launch",
            "arguments": {
                "jvm": ["-Dloader.gameVersion=${version_name}"],
                "game": ["--tweakClass", "example.Tweaker"]
            }
        }"#,
        )
        .unwrap();
        let version = version.with_patch(patch.resolve());
        let mut options = options();
        options.resolution = Some((920, 620));
        let args = build_command_for(&version, &options, &windows(&options)).args;
        let main = args
            .iter()
            .position(|a| a == "net.minecraft.launchwrapper.Launch")
            .unwrap();
        let jvm = &args[..main];
        assert!(jvm.contains(&"-Djava.library.path=natives".into()));
        assert!(jvm.contains(&"-Dloader.gameVersion=1.8.9".into()));
        assert!(
            jvm.windows(2)
                .any(|p| p[0] == "-cp" && p[1].ends_with("1.8.9.jar"))
        );
        assert_eq!(
            args[main + 1..],
            [
                "--username",
                "Steve",
                "--session",
                "token:token:uuid",
                "--userType",
                "msa",
                "--width",
                "920",
                "--height",
                "620",
                "--tweakClass",
                "example.Tweaker",
            ]
        );
    }

    #[test]
    fn builds_legacy_command() {
        let args = command(LEGACY, &options());

        assert!(args.contains(&"-Djava.library.path=natives".into()));
        let main = args
            .iter()
            .position(|arg| arg == "net.minecraft.client.main.Main")
            .unwrap();
        assert_eq!(
            args[main + 1..],
            [
                "--username",
                "Steve",
                "--session",
                "token:token:uuid",
                "--userType",
                "msa"
            ]
        );
    }
}
