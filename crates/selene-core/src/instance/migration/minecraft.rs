use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::formats::{game_version, profile};
use super::scan::{folder_name, has_game_data, json, local_dir, local_file, path_key, subdirs};
use super::{Discovery, Profile, Source};

pub(super) fn scan(root: &Path, found: &mut Discovery) {
    if !local_dir(root) {
        return;
    }
    let mut standalone = Discovery::default();
    let installed = versions(root, &mut standalone);
    found.skipped += standalone.skipped;
    let before = found.instances.len();
    for file in [
        "launcher_profiles_microsoft_store.json",
        "launcher_profiles.json",
    ] {
        let path = root.join(file);
        if !local_file(&path) {
            continue;
        }
        let data = json(&path);
        let Some(profiles) = data.as_ref().and_then(|d| d["profiles"].as_object()) else {
            found.skipped += 1;
            continue;
        };
        for (key, entry) in profiles.iter().take(4096) {
            let Some(game) = game_folder(entry, root) else {
                found.skipped += 1;
                continue;
            };
            let version = entry["lastVersionId"]
                .as_str()
                .filter(|id| !id.is_empty())
                .or_else(|| entry["type"].as_str())
                .unwrap_or_default();
            let version = match version {
                "latest-release" | "latest-snapshot" => {
                    let Some(v) = latest(&installed, &version["latest-".len()..]) else {
                        continue;
                    };
                    v
                }
                id => id,
            };
            let name = entry["name"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(version);
            let meta = installed.iter().find(|v| v.id == version);
            if let Some(item) = parse(name, version, meta) {
                let shared = game == root;
                let source = Source {
                    game,
                    dedicated: false,
                    mods: None,
                };
                found.add_profile("Minecraft Launcher", item, source, key, shared, None);
            } else {
                found.skipped += 1;
            }
        }
    }

    // Some installs retain the game data after the launcher's profile file is removed.
    if found.instances.len() == before
        && has_game_data(root)
        && let Some(game) = latest(&installed, "release")
        && let Some(profile) = Profile::new(&format!("Minecraft {game}"), game, None)
    {
        found.add_profile(
            "Minecraft Launcher",
            profile,
            Source {
                game: root.to_owned(),
                dedicated: false,
                mods: None,
            },
            "latest-release",
            true,
            None,
        );
    }

    // A named profile can use its version directory as gameDir. Prefer the explicit profile.
    if !standalone.instances.is_empty() {
        let claimed: HashSet<_> = found.instances[before..]
            .iter()
            .map(|item| path_key(&item.source.game))
            .collect();
        found.instances.extend(
            standalone
                .instances
                .into_iter()
                .filter(|item| !claimed.contains(&path_key(&item.source.game))),
        );
    }
}

fn game_folder(entry: &Value, root: &Path) -> Option<PathBuf> {
    match entry["gameDir"].as_str() {
        None if !entry["gameDir"].is_null() => None,
        None | Some("") => Some(root.to_owned()),
        Some(folder) => {
            let dir = root.join(folder);
            (dir == root || has_game_data(&dir)).then_some(dir)
        }
    }
}

struct Version {
    id: String,
    base: Option<String>,
    loader: Option<(String, String)>,
    kind: String,
    released: String,
}

fn versions(root: &Path, found: &mut Discovery) -> Vec<Version> {
    let mut list = Vec::new();
    for dir in subdirs(&root.join("versions"), &mut found.skipped) {
        let Some(id) = folder_name(&dir) else {
            continue;
        };
        let Some(data) = json(&dir.join(format!("{id}.json"))) else {
            continue;
        };
        let version = Version {
            id: id.into(),
            base: data["inheritsFrom"].as_str().map(str::to_owned),
            loader: library(&data),
            kind: data["type"].as_str().unwrap_or("release").into(),
            released: data["releaseTime"].as_str().unwrap_or_default().into(),
        };
        if has_game_data(&dir)
            && let Some(item) = parse(id, id, Some(&version))
        {
            let source = Source {
                game: dir.clone(),
                dedicated: false,
                mods: None,
            };
            found.add_profile("Minecraft", item, source, "", false, None);
        }
        list.push(version);
    }
    list
}

fn latest<'a>(versions: &'a [Version], kind: &str) -> Option<&'a str> {
    versions
        .iter()
        .filter(|v| v.kind == kind && v.base.is_none() && v.loader.is_none() && vanilla(&v.id))
        .max_by(|a, b| {
            a.released
                .cmp(&b.released)
                .then_with(|| crate::loader::compare_versions(&a.id, &b.id))
        })
        .map(|v| v.id.as_str())
}

fn library(data: &Value) -> Option<(String, String)> {
    data["libraries"].as_array()?.iter().find_map(|lib| {
        let mut parts = lib["name"].as_str()?.split(':');
        let tag = match (parts.next()?, parts.next()?) {
            ("net.fabricmc", "fabric-loader") => "fabric",
            ("org.quiltmc", "quilt-loader") => "quilt",
            ("net.minecraftforge", "forge") => "forge",
            ("net.neoforged", "neoforge" | "forge") => "neoforge",
            _ => return None,
        };
        Some((tag.to_owned(), parts.next()?.to_owned()))
    })
}

pub(super) fn vanilla(id: &str) -> bool {
    game_version(id)
        && (id.bytes().all(|c| c.is_ascii_digit() || c == b'.')
            || id.contains("-pre")
            || id.contains("-rc")
            || id.contains("-snapshot-")
            || id.starts_with("rd-")
            || id.starts_with(['a', 'b'])
            || (id.len() == 6 && id.as_bytes()[2] == b'w'))
}

fn parse(name: &str, id: &str, meta: Option<&Version>) -> Option<Profile> {
    let base = meta.and_then(|m| m.base.as_deref());
    if let Some(game) = base
        && let Some((tag, build)) = meta.and_then(|m| m.loader.as_ref())
    {
        return profile(name, game, tag, build);
    }
    for tag in ["fabric", "quilt"] {
        if let Some(rest) = id.strip_prefix(&format!("{tag}-loader-")) {
            let (loader, game) = if let Some(game) = base {
                (rest.strip_suffix(game)?.strip_suffix('-')?, game)
            } else {
                rest.rsplit_once('-')?
            };
            return profile(name, game, tag, loader);
        }
    }
    for tag in ["forge", "neoforge"] {
        if let Some((game, build)) = id.split_once(&format!("-{tag}-")) {
            return profile(name, base.unwrap_or(game), tag, build);
        }
        if let Some(build) = id.strip_prefix(&format!("{tag}-")) {
            return profile(name, base?, tag, build);
        }
    }
    if base.is_some() || !vanilla(id) {
        return None;
    }
    Profile::new(name, id, None)
}
