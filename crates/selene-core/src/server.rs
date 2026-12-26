mod addons;
pub use addons::{
    DeclaredCommand, Report, Update, declared_commands, inspect_addons, remove_addon, update_addon,
};
mod change;
pub use change::{Change, Choices, change, choices};
pub mod completions;
mod fabric;
mod install;
mod launch_jar;
mod paper;
mod progress;
mod purpur;
mod quilt;
pub use progress::{InstallProgress, InstallStage};
mod registry;
pub use registry::{get, list};
mod resources;
pub use resources::{CommandResources, command_resources};
pub mod workspace;
pub use addons::{
    Addon, AddonPreviews, addons, install_addon, install_curseforge_addon, set_addon_enabled,
};
pub use install::{create, versions};

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::{Error, Result, java::JavaRuntime, loader::Loader};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Vanilla,
    Paper,
    Purpur,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl Engine {
    pub(crate) fn plugins(self) -> bool {
        matches!(self, Self::Paper | Self::Purpur)
    }

    fn loader(self) -> Option<Loader> {
        match self {
            Self::Fabric => Some(Loader::Fabric),
            Self::Quilt => Some(Loader::Quilt),
            Self::Forge => Some(Loader::Forge),
            Self::NeoForge => Some(Loader::NeoForge),
            Self::Vanilla | Self::Paper | Self::Purpur => None,
        }
    }

    fn entry_point(self, version: &str, build: &str) -> Result<String> {
        if self.loader().is_some_and(Loader::uses_installer) {
            for value in [version, build] {
                if value.is_empty() || !value.split('.').all(|v| v.parse::<u32>().is_ok()) {
                    return Err(invalid("invalidSettings"));
                }
            }
        }
        let platform = if cfg!(windows) { "win" } else { "unix" };
        Ok(match self {
            Self::Vanilla | Self::Paper | Self::Purpur => "server.jar".into(),
            Self::Fabric => "fabric-server-launch.jar".into(),
            Self::Quilt => "quilt-server-launch.jar".into(),
            Self::Forge => {
                format!("libraries/net/minecraftforge/forge/{version}-{build}/{platform}_args.txt")
            }
            Self::NeoForge => {
                format!("libraries/net/neoforged/neoforge/{build}/{platform}_args.txt")
            }
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub version: String,
    pub engine: Engine,
    pub build: String,
    pub port: u16,
    pub memory_mb: u32,
    pub runtime: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub name: String,
    pub version: String,
    pub engine: Engine,
    pub port: u16,
    pub memory_mb: u32,
    pub accept_eula: bool,
    #[serde(default)]
    pub paper_completions: bool,
    pub archive: Option<workspace::ServerArchive>,
}

fn invalid(reason: &'static str) -> Error {
    Error::Server(reason)
}

fn validate_options(name: &str, port: u16, memory_mb: u32) -> Result<()> {
    if name.trim().is_empty()
        || name.chars().count() > 64
        || name.chars().any(char::is_control)
        || port == 0
        || !(512..=65536).contains(&memory_mb)
    {
        return Err(invalid("invalidSettings"));
    }
    Ok(())
}

fn valid_id(s: &str) -> bool {
    s.strip_prefix("server-")
        .is_some_and(|tail| tail.len() == 16 && tail.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn folder(root: &Path, id: &str) -> Result<PathBuf> {
    if !valid_id(id) {
        return Err(invalid("unknownServer"));
    }
    Ok(root.join(id))
}

fn validate_server(server: &Server, id: &str) -> Result<()> {
    if server.id != id
        || !crate::fs::is_plain_name(&server.runtime)
        || !server
            .runtime
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(invalid("invalidSettings"));
    }
    validate_options(&server.name, server.port, server.memory_mb)
}

pub async fn configure(
    root: &Path,
    id: &str,
    name: &str,
    port: u16,
    memory_mb: u32,
) -> Result<Server> {
    validate_options(name, port, memory_mb)?;
    let _registration = crate::fs::lock_directory(root).await;
    let mut server = get(root, id).await?;
    if server.name != name.trim() {
        server.name = registry::available_name(root, id, name, port).await?;
    } else if server.port != port {
        registry::check_port(root, port).await?;
    }
    server.port = port;
    server.memory_mb = memory_mb;
    crate::fs::write_atomic(
        &folder(root, id)?.join("selene-server.json"),
        &serde_json::to_vec_pretty(&server)?,
    )
    .await?;
    Ok(server)
}

// A blank line ends any continued property. Java takes the last value for each key.
const LOCAL_PREFIX: &[u8] = b"\n\nserver-ip=127.0.0.1\nserver-port=";
const LOCAL_SUFFIX: &[u8] =
    b"\nonline-mode=true\nenable-rcon=false\nenable-query=false\nmanagement-server-enabled=false\n";

fn without_local_settings(bytes: &[u8]) -> Option<&[u8]> {
    let line = bytes.strip_suffix(LOCAL_SUFFIX)?;
    let port = line.rsplit(|&byte| byte == b'=').next()?;
    let parsed = std::str::from_utf8(port).ok()?.parse::<u16>().ok()?;
    if parsed == 0 || port != parsed.to_string().as_bytes() {
        return None;
    }
    line.strip_suffix(port)?.strip_suffix(LOCAL_PREFIX)
}

fn local_properties(mut original: &[u8], port: u16) -> Vec<u8> {
    while let Some(previous) = without_local_settings(original) {
        original = previous;
    }
    [
        original,
        LOCAL_PREFIX,
        port.to_string().as_bytes(),
        LOCAL_SUFFIX,
    ]
    .concat()
}

async fn bind_locally(dir: &Path, port: u16) -> Result<()> {
    let path = dir.join("server.properties");
    tokio::task::spawn_blocking(move || {
        let original = match path.symlink_metadata() {
            Ok(_) => Some(crate::editor::read_bytes(&path).map_err(workspace::edit_error)?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(Error::io(path, err)),
        };
        let current = original.as_deref();
        let local = local_properties(current.unwrap_or_default(), port);
        if current != Some(&local) {
            crate::editor::write_bytes(&path, &local, current).map_err(workspace::edit_error)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| Error::io(dir, std::io::Error::other(e)))?
}

pub struct ServerProcess {
    pub child: tokio::process::Child,
    pub completions: Option<completions::Listener>,
}

pub async fn start(dir: &Path, runtimes: &Path, server: &Server) -> Result<ServerProcess> {
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, server.port))
        .map_err(|_| invalid("portUnavailable"))?;
    let java = JavaRuntime {
        component: server.runtime.clone(),
        version: String::new(),
        home: runtimes.join(&server.runtime),
    }
    .console_executable();
    let entry = server.engine.entry_point(&server.version, &server.build)?;
    crate::fs::check_unlinked(dir, Path::new(&entry))?;
    if !dir.join(&entry).is_file() {
        return Err(invalid("noServerJar"));
    }
    bind_locally(dir, server.port).await?;
    let mut cmd = Command::new(&java);
    cmd.current_dir(dir)
        .arg("-Djava.awt.headless=true")
        .arg(format!("-Xmx{}M", server.memory_mb));
    if server.engine.loader().is_some_and(Loader::uses_installer) {
        cmd.arg(format!("@{entry}"));
    } else {
        cmd.args(["-jar", &entry]);
    }
    cmd.arg("nogui")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let completions = completions::prepare(dir, server.engine, &mut cmd).await;
    drop(listener);
    let child = cmd.spawn().map_err(|e| Error::io(java, e))?;
    Ok(ServerProcess { child, completions })
}

#[cfg(test)]
mod tests {
    use super::*;

    mod paper;
    mod status;

    fn install_test_pack(dir: &Path) {
        let pack = dir.join("world/datapacks/selene_test");
        let functions = pack.join("data/selene_test/function");
        std::fs::create_dir_all(&functions).unwrap();
        std::fs::write(
            pack.join("pack.mcmeta"),
            r#"{"pack":{"pack_format":61,"description":"Command completion test"}}"#,
        )
        .unwrap();
        let commands = concat!(
            "scoreboard objectives add selene_votes trigger\n",
            "team add SeleneQA\n",
            "bossbar add selene_test:timer {\"text\":\"Timer\"}\n",
            "data modify storage selene_test:global/tasks progress set value 1\n",
            "random value 1..5 selene_test:weather\n",
            "function selene_test:announce {player:'Selene',count:1}\n",
            "execute as @a[tag=selene_qa] run give @s diamond_sword[",
            "enchantments={levels:{\"minecraft:sharpness\":5}},rarity=epic] 1\n",
            "execute as @a[tag=selene_qa] run give @s potion[potion_contents={",
            "potion:'minecraft:swiftness',custom_effects:[{id:'minecraft:regeneration',",
            "duration:25,amplifier:2,show_particles:false}]}]\n",
            "execute as @a[tag=selene_qa] run particle dust{color:[1f,0f,0f],scale:1f} ",
            "~ ~ ~ 0 0 0 0 1 force\n",
            "execute as @a[tag=selene_qa] run particle block{block_state:{",
            "Name:'minecraft:oak_stairs',Properties:{facing:'east'}}}\n",
            "execute as @a[tag=selene_qa] run particle item{item:{id:'minecraft:diamond',",
            "components:{rarity:'epic'}}}\n",
            "execute as @a[tag=selene_qa] run particle vibration{destination:{",
            "type:block,pos:[1,2,3]},arrival_in_ticks:10}\n",
            "execute as @a[tag=selene_qa] run particle trail{target:[1,2,3],color:16711680,duration:20}\n",
        );
        std::fs::write(functions.join("check.mcfunction"), commands).unwrap();
        let announce = concat!(
            "$data modify storage selene_test:macro name set value '$(player)'\n",
            "$data modify storage selene_test:macro count set value \\\n",
            "   $(count)\n",
        );
        std::fs::write(functions.join("announce.mcfunction"), announce).unwrap();
    }

    fn check_test_pack(dir: &Path, server: &Server, log: &str) {
        assert!(
            log.contains("selene_test:check") && !log.contains("Unknown function"),
            "{log}"
        );
        let names = command_resources(dir, &server.version);
        assert_eq!(names.packs["file/selene_test"], Some(true));
        assert!(names.registries["function"].contains("selene_test:check"));
        assert_eq!(
            names.parameters["selene_test:announce"]
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["count", "player"]
        );
        assert!(names.registries["storage"].contains("selene_test:macro"));
        assert!(names.registries["objective"].contains("selene_votes"));
        assert!(names.registries["trigger"].contains("selene_votes"));
        assert!(names.registries["team"].contains("SeleneQA"));
        assert!(names.registries["bossbar"].contains("selene_test:timer"));
        assert!(names.registries["storage"].contains("selene_test:global/tasks"));
        assert!(names.registries["sequence"].contains("selene_test:weather"));
    }

    pub(super) async fn assert_running(dir: &Path, runtimes: &Path, server: &Server) {
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

        install_test_pack(dir);
        let with_completions = paper::check_installation(dir, server.engine);
        let ServerProcess {
            mut child,
            completions,
        } = start(dir, runtimes, server).await.unwrap();
        assert_eq!(completions.is_some(), with_completions);
        let mut input = child.stdin.take().unwrap();
        let mut out = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let mut err = child.stderr.take().unwrap();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let stdout = tokio::spawn(async move {
            let mut ready = Some(ready_tx);
            let mut logs = String::new();
            while let Some(line) = out.next_line().await.unwrap() {
                if line.contains("Done (")
                    && let Some(tx) = ready.take()
                {
                    let _ = tx.send(());
                }
                logs.push_str(&line);
                logs.push('\n');
            }
            logs
        });
        let stderr = tokio::spawn(async move {
            let mut buf = Vec::new();
            err.read_to_end(&mut buf).await.unwrap();
            String::from_utf8_lossy(&buf).into_owned()
        });
        // A fresh Paper installation remaps the server before the first world can load.
        match tokio::time::timeout(Duration::from_secs(600), ready_rx).await {
            Ok(Ok(())) => {}
            result => {
                let _ = child.kill().await;
                panic!(
                    "server did not become ready: {result:?}\n{}\n{}",
                    stdout.await.unwrap(),
                    stderr.await.unwrap()
                );
            }
        }
        status::check(server.port).await;
        if let Some(listener) = completions {
            paper::check_suggestions(listener).await;
        }
        input
            .write_all(b"function selene_test:check\nlist\nstop\n")
            .await
            .unwrap();
        input.flush().await.unwrap();
        let status = tokio::time::timeout(Duration::from_secs(30), child.wait())
            .await
            .unwrap()
            .unwrap();
        let log = format!("{}\n{}", stdout.await.unwrap(), stderr.await.unwrap());
        assert!(status.success(), "{log}");
        assert!(
            log.contains("Done (") && log.contains("players online"),
            "{log}"
        );
        assert!(dir.join("world/level.dat").is_file(), "{log}");
        assert!(
            !log.contains(paper::DRAFT),
            "A completion request reached the log"
        );
        check_test_pack(dir, server, &log);
        eprintln!(
            "{:?}: checked function, list and stop, world saved",
            server.engine
        );
    }

    #[test]
    fn local_properties_preserve_custom_settings_and_override_network_settings() {
        let original = b"# my settings\r\nmotd=Hello\r\nserver-ip=0.0.0.0\r\nonline-mode=false\r\n";
        let actual = local_properties(original, 25578);
        assert!(actual.starts_with(original));
        assert!(actual.ends_with(b"server-ip=127.0.0.1\nserver-port=25578\nonline-mode=true\nenable-rcon=false\nenable-query=false\nmanagement-server-enabled=false\n"));
        assert_eq!(local_properties(&actual, 25578), actual);
    }

    #[test]
    fn changing_the_port_keeps_a_single_local_settings_block() {
        let owner = b"# owner\r\nmotd=old \xe9\r\nserver-port=23456\r\nmotd=Hello\\";
        let mut bytes = local_properties(owner, 24000);
        for port in [25565, 26000, 3, 65535] {
            bytes = local_properties(&bytes, port);
            assert_eq!(bytes, local_properties(owner, port));
        }
        let mut custom = local_properties(owner, 27000);
        custom.extend_from_slice(b"# note\n");
        assert!(local_properties(&custom, 27001).starts_with(&custom));
    }

    #[tokio::test]
    async fn starting_with_a_missing_server_jar_keeps_the_owners_properties() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let path = dir.join("server.properties");
        let original = b"motd=Owner\n";
        std::fs::write(&path, original).unwrap();
        let server = Server {
            id: "server-0000000000000000".into(),
            name: "Test".into(),
            version: "1.21.4".into(),
            engine: Engine::Vanilla,
            build: "1.21.4".into(),
            port: 0,
            memory_mb: 1024,
            runtime: "java-runtime-delta".into(),
        };
        assert!(start(dir, dir, &server).await.is_err());
        assert_eq!(std::fs::read(path).unwrap(), original);
    }

    #[tokio::test]
    async fn binary_and_oversized_properties_are_not_rewritten() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("server.properties");
        for input in [vec![0, 1, 2], vec![b'x'; 1024 * 1024 + 1]] {
            std::fs::write(&path, &input).unwrap();
            assert!(bind_locally(root.path(), 25565).await.is_err());
            assert!(std::fs::read(&path).unwrap() == input);
        }
    }

    #[test]
    fn invalid_options_cannot_be_saved() {
        assert!(validate_options(" my world ", 25565, 2048).is_ok());
        for (name, port, ram) in [
            ("", 25565, 2048),
            ("a\nb", 25565, 2048),
            ("a", 0, 2048),
            ("a", 25565, 0),
        ] {
            assert!(validate_options(name, port, ram).is_err());
        }
    }
}
