use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::fs;

use super::{Engine, Server, invalid};
use crate::download::{self, Download};
use crate::modrinth::{self, DependencyType, Target, Version};
use crate::{Error, Result, http};

#[derive(Debug, Serialize)]
pub struct Addon {
    pub name: String,
    pub enabled: bool,
}

async fn directory(server: &Server, dir: &Path) -> Result<PathBuf> {
    let path = dir.join(match server.engine {
        Engine::Fabric => "mods",
        Engine::Paper => "plugins",
        Engine::Vanilla => return Err(invalid("noAddons")),
    });
    match fs::symlink_metadata(&path).await {
        Ok(m) if m.is_dir() && !m.is_symlink() => Ok(path),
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
    let mut files = fs::read_dir(&path).await.map_err(|e| Error::io(&path, e))?;
    let mut found = Vec::new();
    while let Some(entry) = files.next_entry().await.map_err(|e| Error::io(&path, e))? {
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
            found.push(Addon {
                name: jar.to_owned(),
                enabled: disabled.is_none(),
            });
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

// tempfile uses the platform's no-replace operation. On failure the source must survive,
// including when the source is an owner's manually installed plugin.
fn move_new(from: &Path, to: &Path) -> Result<()> {
    let mut path = tempfile::TempPath::try_from_path(from).map_err(|e| Error::io(from, e))?;
    path.disable_cleanup(true);
    path.persist_noclobber(to)
        .map_err(|e| Error::io(to, e.error))
}

pub async fn set_addon_enabled(
    server: &Server,
    dir: &Path,
    name: &str,
    enabled: bool,
) -> Result<()> {
    if !jar_name(name) {
        return Err(invalid("invalidAddon"));
    }
    let path = directory(server, dir).await?;
    let on = path.join(name);
    let off = path.join(format!("{name}.disabled"));
    let (from, to) = if enabled { (off, on) } else { (on, off) };
    if !fs::symlink_metadata(&from)
        .await
        .is_ok_and(|m| m.is_file() && !m.is_symlink())
    {
        return Err(invalid("invalidAddon"));
    }
    move_new(&from, &to)
}

#[derive(Deserialize)]
struct Project {
    id: String,
    server_side: String,
}

fn project_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 128
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

async fn resolve(
    client: &Client,
    server: &Server,
    key: &str,
    existing: &HashMap<String, Version>,
) -> Result<Vec<Version>> {
    let target = Target {
        game_version: &server.version,
        loaders: match server.engine {
            Engine::Fabric => &["fabric"],
            Engine::Paper => &["paper", "spigot", "bukkit"],
            Engine::Vanilla => return Err(invalid("noAddons")),
        },
    };
    let mut queue = VecDeque::from([(key.to_owned(), None::<String>)]);
    let mut chosen = HashMap::new();
    let mut plan = Vec::new();
    while let Some((id, pinned)) = queue.pop_front() {
        if !project_key(&id) || chosen.len() >= 128 {
            return Err(invalid("invalidAddon"));
        }
        let project: Project =
            http::get_json(client, &format!("https://api.modrinth.com/v2/project/{id}")).await?;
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
            modrinth::compatible_versions(client, &project.id, target)
                .await?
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
        plan.push(version);
    }
    for v in plan.iter().chain(existing.values()) {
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

pub async fn install_addon(client: &Client, server: &Server, dir: &Path, key: &str) -> Result<()> {
    let path = directory(server, dir).await?;
    let mut hashes = Vec::new();
    let mut disabled_hashes = HashSet::new();
    for addon in addons(server, dir).await? {
        if addon.enabled {
            hashes.push(download::sha1_file(&path.join(addon.name)).await?);
        } else {
            disabled_hashes
                .insert(download::sha1_file(&path.join(format!("{}.disabled", addon.name))).await?);
        }
    }
    let disabled =
        modrinth::versions_by_hash(client, &disabled_hashes.into_iter().collect::<Vec<_>>())
            .await?;
    let existing = modrinth::versions_by_hash(client, &hashes)
        .await?
        .into_values()
        .map(|v| (v.project_id.clone(), v))
        .collect();
    let versions = resolve(client, server, key.trim(), &existing).await?;
    let work = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(&path)
        .map_err(|e| Error::io(&path, e))?;
    let mut downloads = Vec::new();
    let mut names = HashSet::new();
    for version in versions {
        if disabled
            .values()
            .any(|v| v.project_id == version.project_id)
        {
            return Err(invalid("addonDisabled"));
        }
        let file = version
            .primary_file()
            .ok_or_else(|| invalid("invalidAddon"))?;
        if !jar_name(&file.filename)
            || !names.insert(file.filename.clone())
            || file.hashes.sha1.len() != 40
        {
            return Err(invalid("invalidAddon"));
        }
        downloads.push(Download {
            url: file.url.clone(),
            path: work.path().join(&file.filename),
            sha1: file.hashes.sha1.clone(),
            size: file.size,
        });
    }
    download::download_all(client, downloads, 4, |_| {}).await?;
    let mut installed: Vec<PathBuf> = Vec::new();
    for name in names {
        let dest = path.join(&name);
        if let Err(err) = move_new(&work.path().join(name), &dest) {
            for new_file in installed {
                fs::remove_file(&new_file)
                    .await
                    .map_err(|e| Error::io(new_file, e))?;
            }
            return Err(err);
        }
        installed.push(dest);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
