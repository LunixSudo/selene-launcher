mod catalog;
use catalog::AddonFile;
pub use catalog::AddonPreviews;
mod commands;
pub(super) use commands::plugin_matches;
mod curseforge;
mod inventory;
pub use commands::{DeclaredCommand, declared_commands};
pub use inventory::{Report, Update, inspect_addons, remove_addon};

pub use curseforge::install_curseforge_addon;

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::fs;

use super::{Engine, Server, invalid};
use crate::download::{self, Download};
use crate::modrinth::{self, DependencyType, Target, Version};
use crate::mods::RemoteFile;
use crate::{Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize, Eq, PartialEq)]
pub struct Addon {
    pub name: String,
    pub enabled: bool,
    pub sha1: String,
    pub fingerprint: Option<u32>,
}

fn addon_path(server: &Server, dir: &Path) -> Result<PathBuf> {
    Ok(dir.join(match server.engine {
        Engine::Fabric | Engine::Quilt | Engine::Forge | Engine::NeoForge => "mods",
        Engine::Paper | Engine::Purpur => "plugins",
        Engine::Vanilla => return Err(invalid("noAddons")),
    }))
}

async fn directory(server: &Server, dir: &Path) -> Result<PathBuf> {
    let path = addon_path(server, dir)?;
    match fs::symlink_metadata(&path).await {
        Ok(m) if m.is_dir() && !crate::fs::is_link(&m) => Ok(path),
        Ok(_) => Err(invalid("invalidAddonDirectory")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&path)
                .await
                .map_err(|e| Error::io(&path, e))?;
            Ok(path)
        }
        Err(e) => Err(Error::io(path, e)),
    }
}

fn jar_name(name: &str) -> bool {
    crate::fs::is_plain_name(name)
        && name.to_ascii_lowercase().ends_with(".jar")
        && !name.chars().any(char::is_control)
}

pub async fn addons(server: &Server, dir: &Path) -> Result<Vec<Addon>> {
    if server.engine == Engine::Vanilla {
        return Ok(Vec::new());
    }
    let path = directory(server, dir).await?;
    read_addons(&path).await
}

async fn read_addons(path: &Path) -> Result<Vec<Addon>> {
    let mut files = fs::read_dir(path).await.map_err(|e| Error::io(path, e))?;
    let mut found = Vec::new();
    while let Some(entry) = files.next_entry().await.map_err(|e| Error::io(path, e))? {
        if !entry
            .file_type()
            .await
            .map_err(|e| Error::io(entry.path(), e))?
            .is_file()
        {
            continue;
        }
        let filename = entry.file_name();
        let name = filename.to_string_lossy();
        let disabled = name.strip_suffix(".disabled");
        let jar = disabled.unwrap_or(&name);
        if jar_name(jar) {
            found.push(Addon::inspect(&entry.path(), jar.to_owned(), disabled.is_none()).await?);
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name).then(a.enabled.cmp(&b.enabled)));
    Ok(found)
}

// tempfile can move a file without overwriting the destination. Turn off cleanup so a failed move
// keeps the original, which might be a plugin the owner installed by hand.
pub(super) fn move_new(from: &Path, to: &Path) -> Result<()> {
    let mut path = tempfile::TempPath::try_from_path(from).map_err(|e| Error::io(from, e))?;
    path.disable_cleanup(true);
    path.persist_noclobber(to)
        .map_err(|e| Error::io(to, e.error))
}

pub async fn set_addon_enabled(
    server: &Server,
    dir: &Path,
    file: &Addon,
    enabled: bool,
) -> Result<()> {
    if enabled == file.enabled {
        return Err(invalid("invalidAddon"));
    }
    let path = directory(server, dir).await?;
    let from = file.checked_path(&path).await?;
    let to = if enabled {
        path.join(&file.name)
    } else {
        path.join(format!("{}.disabled", file.name))
    };
    move_new(&from, &to)
}

#[derive(Clone, Deserialize)]
struct Project {
    id: String,
    #[serde(default)]
    title: String,
    server_side: String,
}

fn project_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 128
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

impl Server {
    pub(crate) fn addon_target(&self) -> Result<Target<'_>> {
        Ok(Target {
            game_version: &self.version,
            loaders: match self.engine {
                Engine::Paper => &["paper", "spigot", "bukkit"],
                Engine::Purpur => &["purpur", "paper", "spigot", "bukkit"],
                Engine::Vanilla => return Err(invalid("noAddons")),
                engine => {
                    return Ok(Target::new(
                        crate::mods::ContentKind::Mod,
                        &self.version,
                        engine.loader(),
                    ));
                }
            },
        })
    }
}

async fn resolve(
    client: &Client,
    server: &Server,
    key: &str,
    existing: &HashMap<String, Version>,
    installing: bool,
) -> Result<Vec<(String, Version)>> {
    let target = server.addon_target()?;
    let mut queue = VecDeque::from([(key.to_owned(), None::<String>)]);
    let mut chosen = HashMap::new();
    let mut plan = Vec::new();
    while let Some((id, pinned)) = queue.pop_front() {
        if !project_key(&id) || chosen.len() >= 128 {
            return Err(invalid("invalidAddon"));
        }
        let info = || modrinth::project_info(client, &id);
        let project: Project = if installing {
            static PROJECTS: std::sync::LazyLock<crate::http::CatalogMemo<String, Project>> =
                std::sync::LazyLock::new(Default::default);
            PROJECTS.get(id.clone(), info).await?
        } else {
            info().await?
        };
        if project.server_side == "unsupported" {
            return Err(invalid("incompatibleAddon"));
        }
        if let Some(version) = chosen
            .get(&project.id)
            .or_else(|| existing.get(&project.id).map(|v| &v.id))
        {
            if pinned.as_ref().is_some_and(|v| v != version) {
                return Err(invalid("dependencyConflict"));
            }
            if plan.is_empty() && chosen.is_empty() {
                return Err(invalid("alreadyInstalled"));
            }
            continue;
        }
        let version = if let Some(pin) = pinned {
            if !project_key(&pin) {
                return Err(invalid("invalidAddon"));
            }
            modrinth::version(client, &pin).await?
        } else {
            let versions = if installing {
                modrinth::install_versions(client, &project.id, target).await?
            } else {
                modrinth::compatible_versions(client, &project.id, target).await?
            };
            versions
                .into_iter()
                .find(|v| v.version_type == "release" && target.accepts(v))
                .ok_or_else(|| invalid("incompatibleAddon"))?
        };
        if version.project_id != project.id || !target.accepts(&version) {
            return Err(invalid("incompatibleAddon"));
        }
        for dep in &version.dependencies {
            if dep.dependency_type == DependencyType::Required {
                let id = dep
                    .project_id
                    .as_ref()
                    .ok_or_else(|| invalid("dependencyConflict"))?;
                queue.push_back((id.clone(), dep.version_id.clone()));
            }
        }
        chosen.insert(project.id, version.id.clone());
        plan.push((project.title, version));
    }
    for v in plan.iter().map(|(_, v)| v).chain(existing.values()) {
        if v.dependencies.iter().any(|d| {
            d.dependency_type == DependencyType::Incompatible
                && d.project_id.as_ref().is_some_and(|id| {
                    chosen
                        .get(id)
                        .or_else(|| existing.get(id).map(|other| &other.id))
                        .is_some_and(|ver| d.version_id.as_ref().is_none_or(|pin| pin == ver))
                })
        }) {
            return Err(invalid("dependencyConflict"));
        }
    }
    Ok(plan)
}

pub async fn update_addon(
    client: &Client,
    api: Option<&crate::curseforge::CurseForge>,
    server: &Server,
    dir: &Path,
    update: &Update,
) -> Result<String> {
    if !update.file.enabled || !jar_name(&update.file.name) {
        return Err(invalid("staleAddon"));
    }
    match update.source {
        crate::content::Source::Modrinth => {
            install_modrinth(client, server, dir, &update.project, Some(update)).await
        }
        crate::content::Source::Curseforge => {
            curseforge::install(client, api, server, dir, &update.project, Some(update)).await
        }
    }
}

pub async fn install_addon(
    client: &Client,
    server: &Server,
    dir: &Path,
    key: &str,
) -> Result<String> {
    install_modrinth(client, server, dir, key.trim(), None).await
}

async fn install_modrinth(
    client: &Client,
    server: &Server,
    dir: &Path,
    key: &str,
    update: Option<&Update>,
) -> Result<String> {
    let path = directory(server, dir).await?;
    let installed = addons(server, dir).await?;
    let plan = plan_modrinth(client, server, &installed, key, update).await?;
    let files = plan.into_iter().map(|item| item.file).collect();
    install_files(client, server, &path, files, update.map(|u| &u.file), None).await
}

async fn plan_modrinth(
    client: &Client,
    server: &Server,
    installed: &[Addon],
    key: &str,
    update: Option<&Update>,
) -> Result<Vec<AddonFile>> {
    let hashes = installed.iter().map(|f| f.sha1.clone()).collect::<Vec<_>>();
    let known = modrinth::versions_by_hash(client, &hashes).await?;
    let mut existing = HashMap::new();
    let mut disabled = HashSet::new();
    let mut old = None;
    for file in installed {
        let Some(version) = known.get(&file.sha1) else {
            continue;
        };
        if !file.enabled {
            disabled.insert(&version.project_id);
        } else if update.is_some_and(|u| &u.file == file && version.project_id == key) {
            old = Some(version);
        } else {
            existing.insert(version.project_id.clone(), version.clone());
        }
    }
    if update.is_some() && old.is_none() {
        return Err(invalid("staleAddon"));
    }
    let versions = resolve(client, server, key, &existing, update.is_none()).await?;
    if let (Some(u), Some(current)) = (update, old) {
        let (_, next) = versions.first().ok_or_else(|| invalid("staleAddon"))?;
        if next.id != u.release || !inventory::newer_modrinth(current, next) {
            return Err(invalid("staleAddon"));
        }
        if existing.values().any(|v| {
            v.dependencies.iter().any(|d| {
                d.dependency_type == DependencyType::Required
                    && d.project_id.as_deref() == Some(key)
                    && d.version_id.as_ref().is_some_and(|pin| pin != &next.id)
            })
        }) {
            return Err(invalid("dependencyConflict"));
        }
    }
    let mut files = Vec::new();
    for (title, version) in versions {
        if disabled.contains(&version.project_id) {
            return Err(invalid("addonDisabled"));
        }
        let file = version
            .remote_file()
            .ok_or_else(|| invalid("invalidAddon"))?;
        files.push(AddonFile {
            id: version.project_id.clone(),
            title,
            file,
            version: Some(version),
        });
    }
    Ok(files)
}

fn valid_download(file: &RemoteFile) -> bool {
    reqwest::Url::parse(&file.url).is_ok_and(|url| {
        url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|host| host == "cdn.modrinth.com" || host.ends_with(".forgecdn.net"))
    }) && jar_name(&file.file_name)
        && file.size > 0
        && file.sha1.len() == 40
        && file.sha1.bytes().all(|c| c.is_ascii_hexdigit())
}

fn validate_jar(path: &Path, engine: Engine, version: &str) -> Result<()> {
    let file = std::fs::File::open(path).map_err(|err| Error::io(path, err))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| invalid("invalidAddon"))?;
    match engine {
        Engine::Vanilla => Err(invalid("noAddons")),
        Engine::Paper | Engine::Purpur => {
            if archive.by_name("plugin.yml").is_ok() || archive.by_name("paper-plugin.yml").is_ok()
            {
                return Ok(());
            }
            Err(invalid("incompatibleAddon"))
        }
        Engine::Forge | Engine::NeoForge => {
            let marker = if engine == Engine::Forge
                || crate::loader::compare_versions(version, "1.20.5").is_lt()
            {
                "META-INF/mods.toml"
            } else {
                "META-INF/neoforge.mods.toml"
            };
            archive
                .by_name(marker)
                .map(|_| ())
                .map_err(|_| invalid("incompatibleAddon"))
        }
        Engine::Fabric | Engine::Quilt => {
            if engine == Engine::Quilt
                && let Ok(manifest) = archive.by_name("quilt.mod.json")
            {
                let data: serde_json::Value = serde_json::from_reader(manifest.take(1024 * 1024))
                    .map_err(|_| invalid("invalidAddon"))?;
                if !data["quilt_loader"].is_object() || data["minecraft"]["environment"] == "client"
                {
                    return Err(invalid("incompatibleAddon"));
                }
                return Ok(());
            }
            let manifest = archive
                .by_name("fabric.mod.json")
                .map_err(|_| invalid("incompatibleAddon"))?;
            let data: serde_json::Value = serde_json::from_reader(manifest.take(1024 * 1024))
                .map_err(|_| invalid("invalidAddon"))?;
            if data["environment"] == "client" || data["side"] == "client" {
                return Err(invalid("incompatibleAddon"));
            }
            Ok(())
        }
    }
}

async fn install_files(
    client: &Client,
    server: &Server,
    path: &Path,
    files: Vec<RemoteFile>,
    replacing: Option<&Addon>,
    transfers: Option<&download::CatalogTransfers>,
) -> Result<String> {
    // Both resolvers put the requested project before its dependencies.
    let primary = files
        .first()
        .ok_or_else(|| invalid("invalidAddon"))?
        .sha1
        .to_ascii_lowercase();
    let work = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(path)
        .map_err(|e| Error::io(path, e))?;
    let mut downloads = Vec::new();
    let mut names = HashSet::new();
    for (index, file) in files.into_iter().enumerate() {
        if !valid_download(&file) || !names.insert(file.file_name.to_ascii_lowercase()) {
            return Err(invalid("invalidAddon"));
        }
        let same_name = index == 0 && replacing.is_some_and(|old| old.name == file.file_name);
        if !same_name
            && path
                .join(&file.file_name)
                .try_exists()
                .map_err(|e| Error::io(path, e))?
        {
            return Err(invalid("alreadyInstalled"));
        }
        if path
            .join(format!("{}.disabled", file.file_name))
            .try_exists()
            .map_err(|e| Error::io(path, e))?
        {
            return Err(invalid("addonDisabled"));
        }
        downloads.push(Download {
            url: file.url,
            path: work.path().join(&file.file_name),
            sha1: file.sha1,
            size: file.size,
        });
    }
    let staged: Vec<_> = downloads.iter().map(|d| d.path.clone()).collect();
    download::catalog::download(client, transfers, downloads, |_| {}).await?;
    // Check the whole plan before the server can see any of the files.
    let engine = server.engine;
    let version = server.version.clone();
    let mut staged = tokio::task::spawn_blocking(move || {
        for file in &staged {
            validate_jar(file, engine, &version)?;
        }
        Ok::<_, Error>(staged)
    })
    .await
    .map_err(|_| invalid("invalidAddon"))??;
    if replacing.is_none() {
        // Install the parent last. If it's already there when the queue resumes, its dependencies
        // are there too.
        staged.rotate_left(1);
    }
    publish(path, &staged, replacing).await?;
    Ok(primary)
}

async fn publish(path: &Path, staged: &[PathBuf], replacing: Option<&Addon>) -> Result<()> {
    let destinations = staged
        .iter()
        .map(|file| {
            file.file_name()
                .map(|n| path.join(n))
                .ok_or_else(|| invalid("invalidAddon"))
        })
        .collect::<Result<Vec<_>>>()?;
    let previous = if let Some(old) = replacing {
        Some((old.archive(path).await?, path.join(old.filename())))
    } else {
        None
    };
    // Don't await anything between the first rename and the end of the commit or rollback.
    for (index, (file, dest)) in staged.iter().zip(&destinations).enumerate() {
        if let Err(err) = move_new(file, dest) {
            let mut rollback_error = None;
            for (file, installed) in staged[..index].iter().zip(&destinations) {
                if let Err(e) = move_new(installed, file) {
                    rollback_error = Some(e);
                }
            }
            if let Some((backup, original)) = previous {
                move_new(&backup, &original)?;
            }
            return Err(rollback_error.unwrap_or(err));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{Source, search_server_addons};
    use crate::curseforge::CurseForge;
    use crate::http;
    use std::io::Write;

    pub(super) fn server(engine: Engine) -> Server {
        Server {
            id: "catalog".into(),
            name: "Catalog".into(),
            version: "1.21.4".into(),
            engine,
            build: String::new(),
            port: 25565,
            memory_mb: 2048,
            runtime: String::new(),
        }
    }

    #[test]
    fn targets_match_the_server_not_the_player_profile() {
        let paper = server(Engine::Paper);
        assert_eq!(
            paper.addon_target().unwrap().loaders,
            ["paper", "spigot", "bukkit"]
        );
        assert_eq!(paper.curseforge_target().unwrap(), (5, None));
        let fabric = server(Engine::Fabric);
        assert_eq!(fabric.addon_target().unwrap().loaders, ["fabric"]);
        assert_eq!(
            fabric.curseforge_target().unwrap(),
            (6, Some(crate::loader::Loader::Fabric))
        );
        let vanilla = server(Engine::Vanilla);
        assert!(vanilla.addon_target().is_err());
        assert!(vanilla.curseforge_target().is_err());
    }

    #[test]
    fn only_verified_catalog_jar_locations_are_accepted() {
        let mut file = RemoteFile {
            file_name: "one.jar".into(),
            url: "https://cdn.modrinth.com/one.jar".into(),
            sha1: "d".repeat(40),
            size: 15,
        };
        assert!(valid_download(&file));
        for url in [
            "https://cdn.modrinth.com.fake/one.jar",
            "http://edge.forgecdn.net/file",
            "file:///test",
        ] {
            file.url = url.into();
            assert!(!valid_download(&file));
        }
        file.url = "https://edge.forgecdn.net/file".into();
        assert!(valid_download(&file));
        file.file_name = "../outside.jar".into();
        assert!(!valid_download(&file));
    }

    #[test]
    fn rejects_client_only_or_wrong_engine_before_publishing() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("addon.jar");
        let write_jar = |name: &str, data: &str| {
            let mut jar = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            jar.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            jar.write_all(data.as_bytes()).unwrap();
            jar.finish().unwrap();
        };
        write_jar("fabric.mod.json", r#"{"environment":"client"}"#);
        assert!(validate_jar(&path, Engine::Fabric, "1.21.4").is_err());
        assert!(validate_jar(&path, Engine::Paper, "1.21.4").is_err());
        write_jar("fabric.mod.json", r#"{"environment":"*"}"#);
        assert!(validate_jar(&path, Engine::Fabric, "1.21.4").is_ok());
        for descriptor in ["plugin.yml", "paper-plugin.yml"] {
            write_jar(descriptor, "name: example");
            assert!(validate_jar(&path, Engine::Paper, "1.21.4").is_ok());
            assert!(validate_jar(&path, Engine::Fabric, "1.21.4").is_err());
        }
    }

    #[tokio::test]
    #[ignore = "queries Modrinth and downloads JARs to temporary folders"]
    async fn live_modrinth_addons() {
        live_catalog(Source::Modrinth, None).await;
    }

    #[tokio::test]
    #[ignore = "queries CurseForge with CURSEFORGE_API_KEY and downloads JARs to temporary folders"]
    async fn live_curseforge_addons() {
        let key = std::env::var("CURSEFORGE_API_KEY").unwrap();
        let api = CurseForge::new(http::client().unwrap(), Some(&key)).unwrap();
        live_catalog(Source::Curseforge, Some(&api)).await;
    }

    async fn live_catalog(source: Source, api: Option<&CurseForge>) {
        let client = http::client().unwrap();
        for (engine, text) in [(Engine::Paper, "WorldEdit"), (Engine::Fabric, "Lithium")] {
            let server = server(engine);
            let temp = tempfile::tempdir().unwrap();
            let page = search_server_addons(&client, api, &server, source, text, 0)
                .await
                .unwrap();
            let hits = serde_json::to_value(page).unwrap();
            let hit = hits["hits"]
                .as_array()
                .unwrap()
                .iter()
                .find(|h| {
                    h["title"].as_str().is_some_and(|s| {
                        s == text || s == "WorldEdit for Bukkit" || s == "Lithium (Fabric/NeoForge)"
                    })
                })
                .unwrap();
            let project = hit["id"].as_str().unwrap();
            let install = || async {
                match source {
                    Source::Modrinth => install_addon(&client, &server, temp.path(), project).await,
                    Source::Curseforge => {
                        install_curseforge_addon(&client, api, &server, temp.path(), project).await
                    }
                }
            };
            let previews = AddonPreviews::default();
            let item = crate::content::ProjectRef {
                source,
                id: project.to_owned(),
            };
            let plan = previews
                .preview(&client, api, &server, temp.path(), item.clone(), None)
                .await
                .unwrap();
            let advisory = previews
                .preview(
                    &client,
                    api,
                    &server,
                    temp.path(),
                    item.clone(),
                    Some(vec![]),
                )
                .await
                .unwrap();
            assert!(advisory.ticket.is_none());
            assert_eq!(advisory.mods[0].project, item);
            assert!(!addon_path(&server, temp.path()).unwrap().exists());
            let ticket = plan.ticket.unwrap();
            let primary = previews
                .install(&client, &server, temp.path(), &item, ticket)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(plan.mods[0].sha1, primary);
            assert_eq!(
                previews
                    .install(&client, &server, temp.path(), &item, ticket)
                    .await
                    .unwrap(),
                None
            );
            let files = addons(&server, temp.path()).await.unwrap();
            assert!(files.iter().any(|file| file.sha1 == primary));
            let report =
                serde_json::to_value(inspect_addons(&client, api, &server, &files).await.unwrap())
                    .unwrap();
            assert!(
                report["matches"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|m| m["source"] == serde_json::to_value(source).unwrap()
                        && m["project"] == project
                        && m["sha1"] == primary)
            );
            if engine == Engine::Fabric {
                live_update(&client, api, &server, source, project).await;
            }
            assert!(files.iter().any(|f| {
                f.name
                    .to_ascii_lowercase()
                    .contains(&text.to_ascii_lowercase())
            }));
            assert!(matches!(
                install().await,
                Err(Error::Server("alreadyInstalled"))
            ));
            assert_eq!(
                files.len(),
                addons(&server, temp.path()).await.unwrap().len()
            );
        }
    }

    async fn live_update(
        client: &Client,
        api: Option<&CurseForge>,
        server: &Server,
        source: Source,
        project: &str,
    ) {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("server-0123456789abcdef");
        std::fs::create_dir(&dir).unwrap();
        let path = directory(server, &dir).await.unwrap();
        let previous = match source {
            Source::Modrinth => {
                let target = server.addon_target().unwrap();
                modrinth::compatible_versions(client, project, target)
                    .await
                    .unwrap()
                    .into_iter()
                    .filter(|v| v.version_type == "release" && target.accepts(v))
                    .nth(1)
                    .and_then(|v| v.remote_file())
            }
            Source::Curseforge => {
                let id = project.parse::<u32>().unwrap();
                let (_, loader) = server.curseforge_target().unwrap();
                api.unwrap()
                    .compatible_files(id, &server.version, loader)
                    .await
                    .unwrap()
                    .into_iter()
                    .filter(|f| server.accepts(f, id))
                    .nth(1)
                    .and_then(|f| f.remote_file())
            }
        }
        .expect("a fixture with at least two releases");
        let before = previous.sha1.clone();
        install_files(client, server, &path, vec![previous], None, None)
            .await
            .unwrap();
        let files = addons(server, &dir).await.unwrap();
        let scan = serde_json::to_value(inspect_addons(client, api, server, &files).await.unwrap())
            .unwrap();
        let candidate = scan["matches"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| {
                m["source"] == serde_json::to_value(source).unwrap() && m["project"] == project
            })
            .unwrap();
        let change = Update {
            file: files[0].clone(),
            source,
            project: project.into(),
            release: candidate["update"]["id"].as_str().unwrap().into(),
        };
        update_addon(client, api, server, &dir, &change)
            .await
            .unwrap();
        let updated = addons(server, &dir).await.unwrap();
        assert_ne!(updated[0].sha1, before);
        assert!(
            update_addon(client, api, server, &dir, &change)
                .await
                .is_err()
        );
        assert_eq!(addons(server, &dir).await.unwrap(), updated);
        remove_addon(server, &dir, &updated[0]).await.unwrap();
        assert_eq!(addons(server, &dir).await.unwrap(), Vec::<Addon>::new());
    }

    #[test]
    fn collisions_preserve_both_files() {
        let temp = tempfile::tempdir().unwrap();
        let a = temp.path().join("a.jar");
        let b = temp.path().join("a.jar.disabled");
        std::fs::write(&a, b"first").unwrap();
        std::fs::write(&b, b"second").unwrap();
        assert!(move_new(&a, &b).is_err());
        assert_eq!(std::fs::read(a).unwrap(), b"first");
        assert_eq!(std::fs::read(b).unwrap(), b"second");
    }

    #[tokio::test]
    async fn toggle_checks_the_selected_file_and_preserves_a_conflicting_copy() {
        let dir = tempfile::tempdir().unwrap();
        let paper = server(Engine::Paper);
        let plugins = directory(&paper, dir.path()).await.unwrap();
        let on = plugins.join("tools.jar");
        let off = plugins.join("tools.jar.disabled");
        std::fs::write(&on, b"first").unwrap();
        let selected = addons(&paper, dir.path()).await.unwrap().pop().unwrap();
        std::fs::write(&on, b"replacement").unwrap();
        assert!(
            set_addon_enabled(&paper, dir.path(), &selected, false)
                .await
                .is_err()
        );
        assert!(!off.exists());
        std::fs::write(&on, b"first").unwrap();
        set_addon_enabled(&paper, dir.path(), &selected, false)
            .await
            .unwrap();
        let disabled = addons(&paper, dir.path()).await.unwrap().pop().unwrap();
        assert!(!disabled.enabled);
        std::fs::write(&on, b"different").unwrap();
        assert!(
            set_addon_enabled(&paper, dir.path(), &disabled, true)
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&on).unwrap(), b"different");
        assert_eq!(std::fs::read(&off).unwrap(), b"first");
        std::fs::remove_file(&on).unwrap();
        set_addon_enabled(&paper, dir.path(), &disabled, true)
            .await
            .unwrap();
        assert_eq!(addons(&paper, dir.path()).await.unwrap(), vec![selected]);
    }

    #[tokio::test]
    async fn archive_only_the_selected_jar_and_reject_external_edits() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("server-0123456789abcdef");
        let plugins = dir.join("plugins");
        std::fs::create_dir_all(&plugins).unwrap();
        let path = plugins.join("tools.jar.disabled");
        std::fs::write(&path, b"first").unwrap();
        let paper = server(Engine::Paper);
        let selected = addons(&paper, &dir).await.unwrap().pop().unwrap();
        std::fs::write(&path, b"second").unwrap();
        assert!(remove_addon(&paper, &dir, &selected).await.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        let updated = addons(&paper, &dir).await.unwrap().pop().unwrap();
        remove_addon(&paper, &dir, &updated).await.unwrap();
        assert!(!path.exists());
        let history = crate::server::workspace::history(&dir).unwrap();
        let slot = std::fs::read_dir(history)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(
            std::fs::read(slot.join("tools.jar.disabled")).unwrap(),
            b"second"
        );
    }

    #[tokio::test]
    async fn failed_dependency_publish_rolls_back_the_previous_version() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("server-0000000000000001");
        let plugins = dir.join("plugins");
        std::fs::create_dir_all(&plugins).unwrap();
        let old = plugins.join("tools.jar");
        std::fs::write(&old, b"original").unwrap();
        let installed = addons(&server(Engine::Purpur), &dir)
            .await
            .unwrap()
            .pop()
            .unwrap();
        let work = tempfile::tempdir_in(&plugins).unwrap();
        let files = [
            work.path().join("tools.jar"),
            work.path().join("dependency.jar"),
        ];
        for path in &files {
            std::fs::write(path, b"new").unwrap();
        }
        std::fs::write(plugins.join("dependency.jar"), b"external").unwrap();
        assert!(publish(&plugins, &files, Some(&installed)).await.is_err());
        assert_eq!(std::fs::read(&old).unwrap(), b"original");
        assert_eq!(
            std::fs::read(plugins.join("dependency.jar")).unwrap(),
            b"external"
        );
        publish(&plugins, &files[..1], Some(&installed))
            .await
            .unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"new");
    }
}
