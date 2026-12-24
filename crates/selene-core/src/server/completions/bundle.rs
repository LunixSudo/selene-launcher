use std::io::{self, Write};
use std::path::Path;

use super::PLUGIN;
use crate::server::{Engine, Server, addons, invalid};
use crate::{Error, Result};

#[cfg(feature = "bundled-paper")]
const JAR: Option<&[u8]> = Some(include_bytes!(
    "../../../../../target/SeleneCompletions.jar"
));
#[cfg(not(feature = "bundled-paper"))]
const JAR: Option<&[u8]> = None;

// Exact builds exercised with the companion. Do not extrapolate to new releases or forks.
const TESTED: &[(Engine, &str, &str)] = &[
    (Engine::Paper, "1.7.10", "2025"),
    (Engine::Paper, "1.8.8", "445"),
    (Engine::Paper, "1.9.4", "775"),
    (Engine::Paper, "1.10.2", "918"),
    (Engine::Paper, "1.11.2", "1106"),
    (Engine::Paper, "1.12", "1169"),
    (Engine::Paper, "1.12.1", "1204"),
    (Engine::Paper, "1.12.2", "1620"),
    (Engine::Paper, "1.13", "173"),
    (Engine::Paper, "1.13.1", "386"),
    (Engine::Paper, "1.13.2", "657"),
    (Engine::Paper, "1.14", "17"),
    (Engine::Paper, "1.14.1", "50"),
    (Engine::Paper, "1.14.2", "107"),
    (Engine::Paper, "1.14.3", "134"),
    (Engine::Paper, "1.14.4", "245"),
    (Engine::Paper, "1.15", "21"),
    (Engine::Paper, "1.15.1", "62"),
    (Engine::Paper, "1.15.2", "393"),
    (Engine::Paper, "1.16.1", "138"),
    (Engine::Paper, "1.16.2", "189"),
    (Engine::Paper, "1.16.3", "253"),
    (Engine::Paper, "1.16.4", "416"),
    (Engine::Paper, "1.16.5", "794"),
    (Engine::Paper, "1.17", "79"),
    (Engine::Paper, "1.17.1", "411"),
    (Engine::Paper, "1.18.1", "216"),
    (Engine::Paper, "1.18.2", "388"),
    (Engine::Paper, "1.19", "81"),
    (Engine::Paper, "1.19.1", "111"),
    (Engine::Paper, "1.19.2", "307"),
    (Engine::Paper, "1.19.3", "448"),
    (Engine::Paper, "1.19.4", "550"),
    (Engine::Paper, "1.20", "17"),
    (Engine::Paper, "1.20.1", "196"),
    (Engine::Paper, "1.20.2", "318"),
    (Engine::Paper, "1.20.4", "499"),
    (Engine::Paper, "1.20.6", "151"),
    (Engine::Paper, "1.21", "130"),
    (Engine::Paper, "1.21.1", "133"),
    (Engine::Paper, "1.21.3", "83"),
    (Engine::Paper, "1.21.4", "232"),
    (Engine::Paper, "1.21.6", "48"),
    (Engine::Paper, "1.21.7", "32"),
    (Engine::Paper, "1.21.8", "60"),
    (Engine::Paper, "1.21.10", "130"),
    (Engine::Paper, "1.21.11", "133"),
    (Engine::Paper, "26.1.2", "74"),
    (Engine::Paper, "26.2", "135"),
    (Engine::Paper, "26.3", "278"),
    (Engine::Purpur, "1.14.1", "63"),
    (Engine::Purpur, "1.14.2", "126"),
    (Engine::Purpur, "1.14.3", "202"),
    (Engine::Purpur, "1.14.4", "337"),
    (Engine::Purpur, "1.15", "346"),
    (Engine::Purpur, "1.15.1", "397"),
    (Engine::Purpur, "1.15.2", "606"),
    (Engine::Purpur, "1.16.1", "710"),
    (Engine::Purpur, "1.16.2", "750"),
    (Engine::Purpur, "1.16.3", "808"),
    (Engine::Purpur, "1.16.4", "956"),
    (Engine::Purpur, "1.16.5", "1171"),
    (Engine::Purpur, "1.17", "1255"),
    (Engine::Purpur, "1.17.1", "1428"),
    (Engine::Purpur, "1.18", "1433"),
    (Engine::Purpur, "1.18.1", "1566"),
    (Engine::Purpur, "1.18.2", "1632"),
    (Engine::Purpur, "1.19", "1735"),
    (Engine::Purpur, "1.19.1", "1751"),
    (Engine::Purpur, "1.19.2", "1858"),
    (Engine::Purpur, "1.19.3", "1933"),
    (Engine::Purpur, "1.19.4", "1985"),
    (Engine::Purpur, "1.20", "1990"),
    (Engine::Purpur, "1.20.1", "2062"),
    (Engine::Purpur, "1.20.2", "2095"),
    (Engine::Purpur, "1.20.4", "2176"),
    (Engine::Purpur, "1.20.6", "2233"),
    (Engine::Purpur, "1.21", "2284"),
    (Engine::Purpur, "1.21.1", "2329"),
    (Engine::Purpur, "1.21.3", "2358"),
    (Engine::Purpur, "1.21.4", "2416"),
    (Engine::Purpur, "1.21.5", "2450"),
    (Engine::Purpur, "1.21.6", "2465"),
    (Engine::Purpur, "1.21.7", "2477"),
    (Engine::Purpur, "1.21.8", "2497"),
    (Engine::Purpur, "1.21.9", "2505"),
    (Engine::Purpur, "1.21.10", "2535"),
    (Engine::Purpur, "1.21.11", "2568"),
    (Engine::Purpur, "26.1.2", "2592"),
    (Engine::Purpur, "26.2", "2633"),
    (Engine::Purpur, "26.3", "2662"),
];

// Tested builds that upstream explicitly labels experimental. Never install by default.
const MANUAL_ONLY: &[(Engine, &str, &str)] = &[
    (Engine::Purpur, "26.4", "2667"),
    (Engine::Purpur, "26.4.1", "2668"),
];

pub fn bundled_builds(manual: bool) -> Vec<(Engine, &'static str, &'static str)> {
    if JAR.is_none() {
        return Vec::new();
    }
    let mut builds = TESTED.to_vec();
    if manual {
        builds.extend_from_slice(MANUAL_ONLY);
    }
    builds
}

fn supported(server: &Server, manual: bool) -> bool {
    let target = (
        server.engine,
        server.version.as_str(),
        server.build.as_str(),
    );
    TESTED.contains(&target) || (manual && MANUAL_ONLY.contains(&target))
}

// Only called in the private staging directory of a fresh installation. An existing
// plugins directory (including a link or disabled / renamed copy) belongs to its owner.
fn install(dir: &Path, jar: &[u8]) -> io::Result<()> {
    std::fs::create_dir(dir.join("plugins"))?;
    write_new(dir, jar)
}

fn write_new(dir: &Path, jar: &[u8]) -> io::Result<()> {
    let mut temporary = tempfile::NamedTempFile::new_in(dir.join("plugins"))?;
    temporary.write_all(jar)?;
    temporary.flush()?;
    temporary.persist_noclobber(dir.join(PLUGIN))?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Setup {
    Install,
    Enable,
}

const CLASS: &str = "io/github/lunixsudo/selene/completions/SeleneCompletions.class";
const DISABLED: &str = "plugins/SeleneCompletions.jar.disabled";

fn requested(dir: &Path, jar: &[u8], action: Setup) -> Result<()> {
    let invalid_addon = || invalid("invalidAddon");
    let plugins = dir.join("plugins");
    crate::fs::check_unlinked(dir, Path::new(PLUGIN))?;
    let entries = match std::fs::read_dir(&plugins) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound && action == Setup::Install => {
            return install(dir, jar).map_err(|e| Error::io(plugins, e));
        }
        Err(e) => return Err(Error::io(plugins, e)),
    };
    let disabled = dir.join(DISABLED);
    for (i, entry) in entries.enumerate() {
        if i >= 4096 {
            return Err(invalid_addon());
        }
        let entry = entry.map_err(|e| Error::io(&plugins, e))?;
        let path = entry.path();
        if path == disabled && action == Setup::Enable {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let name = name.strip_suffix(".disabled").unwrap_or(&name);
        let Some(stem) = name.strip_suffix(".jar") else {
            continue;
        };
        if stem == "selenecompletions"
            || addons::plugin_matches(&path, "SeleneCompletions", CLASS) != Some(false)
        {
            return Err(invalid_addon());
        }
    }
    crate::fs::check_unlinked(dir, Path::new(PLUGIN))?;
    match action {
        Setup::Install => write_new(dir, jar).map_err(|e| Error::io(plugins, e)),
        Setup::Enable => {
            // Other versions and third-party files can only be enabled in the addon manager.
            crate::fs::check_unlinked(dir, Path::new(DISABLED))?;
            let metadata = disabled
                .symlink_metadata()
                .map_err(|e| Error::io(&disabled, e))?;
            if !metadata.is_file() || metadata.len() != jar.len() as u64 {
                return Err(invalid_addon());
            }
            let bytes = std::fs::File::open(&disabled)
                .and_then(|file| crate::fs::read_limited(file, jar.len() as u64))
                .map_err(|e| Error::io(&disabled, e))?;
            if bytes != jar {
                return Err(invalid_addon());
            }
            addons::move_new(&disabled, &dir.join(PLUGIN))
        }
    }
}

pub async fn install_requested(
    dir: &Path,
    server: &Server,
    expected: (Engine, String, String),
    action: Setup,
) -> Result<()> {
    let jar = JAR
        .filter(|_| {
            expected.0 == server.engine
                && expected.1 == server.version
                && expected.2 == server.build
                && supported(server, true)
        })
        .ok_or_else(|| invalid("invalidAddon"))?;
    let dir = dir.to_owned();
    tokio::task::spawn_blocking(move || requested(&dir, jar, action))
        .await
        .map_err(|_| invalid("invalidAddon"))?
}

pub(in crate::server) async fn install_for_new_server(dir: &Path, server: &Server) {
    let Some(jar) = JAR.filter(|_| supported(server, false)) else {
        return;
    };
    let dir = dir.to_owned();
    let result = tokio::task::spawn_blocking(move || install(&dir, jar)).await;
    if !matches!(result, Ok(Ok(()))) {
        log::warn!("Skipped optional Paper suggestions plugin during server creation");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Read;

    fn paper() -> Server {
        Server {
            id: "server-1234567890abcdef".into(),
            name: "test".into(),
            version: "1.21.4".into(),
            engine: Engine::Paper,
            build: "232".into(),
            runtime: "java-runtime-delta".into(),
            port: 25565,
            memory_mb: 1024,
        }
    }

    #[test]
    fn requested_setup_preserves_owners_files_and_only_enables_matching_bytes() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        assert!(requested(dir, b"known", Setup::Enable).is_err());
        assert!(!dir.join("plugins").exists());
        requested(dir, b"known", Setup::Install).unwrap();
        assert!(requested(dir, b"other", Setup::Install).is_err());
        let installed = dir.join(PLUGIN);
        let disabled = dir.join(DISABLED);
        fs::rename(&installed, &disabled).unwrap();
        assert!(requested(dir, b"known", Setup::Install).is_err());
        assert!(requested(dir, b"other", Setup::Enable).is_err());
        assert_eq!(fs::read(&disabled).unwrap(), b"known");
        fs::write(&installed, b"owner").unwrap();
        assert!(requested(dir, b"known", Setup::Enable).is_err());
        assert_eq!(fs::read(&installed).unwrap(), b"owner");
        fs::remove_file(&installed).unwrap();
        requested(dir, b"known", Setup::Enable).unwrap();
        assert!(!disabled.exists());
        assert_eq!(fs::read(installed).unwrap(), b"known");
    }

    #[test]
    fn requested_setup_rejects_renamed_plugins_but_preserves_unrelated_plugins() {
        fn plugin(path: &Path, name: &str) {
            let mut jar = zip::ZipWriter::new(fs::File::create(path).unwrap());
            jar.start_file("plugin.yml", zip::write::SimpleFileOptions::default())
                .unwrap();
            writeln!(jar, "name: {name}").unwrap();
            jar.finish().unwrap();
        }
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        fs::create_dir(dir.join("plugins")).unwrap();
        let copy = dir.join("plugins/custom-name.JAR.disabled");
        plugin(&copy, "SeleneCompletions");
        assert!(requested(dir, b"known", Setup::Install).is_err());
        assert!(!dir.join(PLUGIN).exists());
        if let Some(jar) = JAR {
            fs::write(&copy, jar).unwrap();
            assert!(requested(dir, jar, Setup::Install).is_err());
        }
        plugin(&copy, "OtherPlugin");
        let bytes = fs::read(&copy).unwrap();
        requested(dir, b"known", Setup::Install).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), bytes);
        assert_eq!(fs::read(dir.join(PLUGIN)).unwrap(), b"known");
    }

    #[cfg(unix)]
    #[test]
    fn requested_setup_does_not_follow_links() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let dir = root.path();
        std::os::unix::fs::symlink(outside.path(), dir.join("plugins")).unwrap();
        assert!(requested(dir, b"known", Setup::Install).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        fs::remove_file(dir.join("plugins")).unwrap();
        fs::create_dir(dir.join("plugins")).unwrap();
        let file = outside.path().join("unrelated.jar");
        fs::write(&file, b"known").unwrap();
        std::os::unix::fs::symlink(&file, dir.join(DISABLED)).unwrap();
        assert!(requested(dir, b"known", Setup::Enable).is_err());
        assert!(!dir.join(PLUGIN).exists());
        assert_eq!(fs::read(&file).unwrap(), b"known");
    }

    #[tokio::test]
    async fn stale_or_unavailable_setup_does_not_change_the_server() {
        let root = tempfile::tempdir().unwrap();
        let server = paper();
        let target = (server.engine, server.version.clone(), server.build.clone());
        for stale in [
            (Engine::Purpur, target.1.clone(), target.2.clone()),
            (target.0, "1.21".into(), target.2.clone()),
            (target.0, target.1.clone(), "231".into()),
        ] {
            assert!(
                install_requested(root.path(), &server, stale, Setup::Install)
                    .await
                    .is_err()
            );
            assert!(!root.path().join("plugins").exists());
        }
        let result = install_requested(root.path(), &server, target, Setup::Install).await;
        assert_eq!(result.is_ok(), JAR.is_some());
        assert_eq!(root.path().join(PLUGIN).exists(), JAR.is_some());
    }

    #[test]
    fn only_tested_builds_qualify() {
        let mut server = paper();
        for &(engine, version, build) in TESTED {
            server.engine = engine;
            server.version = version.into();
            server.build = build.into();
            assert!(supported(&server, false));
            server.build.push('0');
            assert!(!supported(&server, false));
        }
        let mut server = paper();
        server.version = "1.21.4-pre1".into();
        assert!(!supported(&server, false));
        for engine in [
            Engine::Vanilla,
            Engine::Purpur,
            Engine::Forge,
            Engine::NeoForge,
            Engine::Fabric,
            Engine::Quilt,
        ] {
            assert!(!supported(&Server { engine, ..paper() }, true));
        }
    }

    #[test]
    fn existing_plugins_and_disabled_copies_are_untouched() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        install(dir, b"original").unwrap();
        assert!(install(dir, b"updated").is_err());
        assert_eq!(fs::read(dir.join(PLUGIN)).unwrap(), b"original");
        let disabled = dir.join("plugins/custom.jar.disabled");
        fs::rename(dir.join(PLUGIN), &disabled).unwrap();
        assert!(install(dir, b"updated").is_err());
        assert!(!dir.join(PLUGIN).exists());
        assert_eq!(fs::read(disabled).unwrap(), b"original");
    }

    #[tokio::test]
    async fn optional_installation_does_not_replace_an_obstruction_or_touch_other_engines() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        install_for_new_server(
            dir,
            &Server {
                engine: Engine::Fabric,
                ..paper()
            },
        )
        .await;
        assert!(!dir.join("plugins").exists());
        fs::write(dir.join("plugins"), b"keep").unwrap();
        install_for_new_server(dir, &paper()).await;
        assert_eq!(fs::read(dir.join("plugins")).unwrap(), b"keep");
        assert!(!dir.join(PLUGIN).exists());
    }

    #[tokio::test]
    async fn installation_matches_the_capabilities_exposed_to_the_console() {
        let versions = bundled_builds(false);
        for &(engine, version, build) in TESTED {
            let root = tempfile::tempdir().unwrap();
            let server = Server {
                engine,
                version: version.into(),
                build: build.into(),
                ..paper()
            };
            install_for_new_server(root.path(), &server).await;
            assert_eq!(versions.contains(&(engine, version, build)), JAR.is_some());
            if let Some(jar) = JAR {
                assert_eq!(fs::read(root.path().join(PLUGIN)).unwrap(), jar);
            } else {
                assert!(!root.path().join("plugins").exists());
            }
        }
    }

    #[tokio::test]
    async fn experimental_builds_require_an_explicit_action() {
        for &(engine, version, build) in MANUAL_ONLY {
            let root = tempfile::tempdir().unwrap();
            let server = Server {
                engine,
                version: version.into(),
                build: build.into(),
                ..paper()
            };
            install_for_new_server(root.path(), &server).await;
            assert!(!root.path().join("plugins").exists());
            assert!(!bundled_builds(false).contains(&(engine, version, build)));
            assert_eq!(
                bundled_builds(true).contains(&(engine, version, build)),
                JAR.is_some()
            );
            let target = (engine, version.into(), build.into());
            let result = install_requested(root.path(), &server, target, Setup::Install).await;
            assert_eq!(result.is_ok(), JAR.is_some());
            assert_eq!(root.path().join(PLUGIN).exists(), JAR.is_some());
        }
    }

    #[test]
    fn bundled_jar_contains_the_plugin_descriptor_and_java_8_entry_point() {
        if let Some(jar) = JAR {
            let mut archive = zip::ZipArchive::new(io::Cursor::new(jar)).unwrap();
            assert!(archive.by_name("plugin.yml").is_ok());
            let mut header = [0; 8];
            archive
                .by_name("io/github/lunixsudo/selene/completions/SeleneCompletions.class")
                .unwrap()
                .read_exact(&mut header)
                .unwrap();
            assert_eq!(header, [0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 52]);
        }
    }
}
