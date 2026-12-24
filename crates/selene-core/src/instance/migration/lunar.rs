use std::path::{Path, PathBuf};

use serde_json::Value;

use super::formats::{loader_id, profile};
use super::minecraft::vanilla;
use super::scan::{
    folder_name, game_subdirectory, has_game_data, json, local_dir, local_file, subdirs,
};
use super::{Discovery, Source};

const LAUNCHER: &str = "Lunar Client";

pub(super) fn scan(root: &Path, global: &Path, found: &mut Discovery) {
    if !local_dir(root) {
        return;
    }
    for dir in subdirs(&root.join("profiles"), &mut found.skipped) {
        match folder_name(&dir) {
            Some("lunar" | "vanilla" | "modpacks" | "custom") => {
                for child in subdirs(&dir, &mut found.skipped) {
                    inspect(&child, global, found);
                }
            }
            _ => inspect(&dir, global, found),
        }
    }
    for dir in subdirs(&root.join("modpacks"), &mut found.skipped) {
        inspect(&dir, global, found);
    }
}

fn inspect(dir: &Path, global: &Path, scan: &mut Discovery) {
    let Some(key) = dir.to_str() else { return };
    let file = dir.join("profile.json");
    let metadata = json(&file);
    if metadata.is_none() && local_file(&file) {
        scan.skipped += 1;
        return;
    }
    let cfg = metadata.unwrap_or_default();
    let mods = dir.join("mods");
    let mut builds = Vec::new();
    for path in subdirs(&mods, &mut scan.skipped) {
        if let Some((tag, game)) = folder_name(&path).and_then(|s| s.split_once('-'))
            && loader_id(tag).is_some()
            && vanilla(game)
        {
            builds.push((tag.to_owned(), game.to_owned(), path));
        }
    }
    let Some(game) = game_folder(dir, &cfg, global) else {
        scan.skipped += 1;
        return;
    };
    let shared = game == global;
    let source_for = |mods| Source {
        game: game.clone(),
        dedicated: game.starts_with(dir),
        mods,
    };
    let name = cfg["name"]
        .as_str()
        .or_else(|| cfg["displayName"].as_str())
        .filter(|s| !s.trim().is_empty());
    let version = [
        cfg["minecraftVersion"].as_str(),
        cfg["gameVersion"].as_str(),
        cfg["version"]["id"].as_str(),
        cfg["version"].as_str(),
        folder_name(dir),
    ]
    .into_iter()
    .flatten()
    .find(|s| vanilla(s));
    let loader = cfg["modLoader"]
        .as_str()
        .or_else(|| cfg["loader"].as_str())
        .or_else(|| cfg["loader"]["type"].as_str())
        .or_else(|| cfg["modLoader"]["type"].as_str());
    let build = cfg["loaderVersion"]
        .as_str()
        .or_else(|| cfg["modLoaderVersion"].as_str())
        .or_else(|| cfg["loader"]["version"].as_str())
        .or_else(|| cfg["modLoader"]["version"].as_str())
        .unwrap_or_default();

    if !builds.is_empty() {
        for (tag, mc, source) in builds {
            let default = format!("Lunar {mc}");
            let pinned = if loader.is_none_or(|l| l.eq_ignore_ascii_case(&tag))
                && version.is_none_or(|v| v == mc)
            {
                build
            } else {
                ""
            };
            if let Some(item) = profile(name.unwrap_or(&default), &mc, &tag, pinned) {
                scan.add_profile(LAUNCHER, item, source_for(Some(source)), key, shared, None);
            } else {
                scan.skipped += 1;
            }
        }
        return;
    }
    let Some(version) = version else {
        scan.skipped += 1;
        return;
    };
    let external_mods = (game != dir && local_dir(&mods)).then_some(mods);
    let default = format!("Lunar {version}");
    let tag = loader.unwrap_or("vanilla");
    if let Some(item) = profile(name.unwrap_or(&default), version, tag, build) {
        scan.add_profile(LAUNCHER, item, source_for(external_mods), key, shared, None);
    } else {
        scan.skipped += 1;
    }
}

fn game_folder(dir: &Path, cfg: &Value, global: &Path) -> Option<PathBuf> {
    for field in [
        "gameDir",
        "gameDirectory",
        "minecraftDirectory",
        "minecraftDir",
    ] {
        if let Some(custom) = cfg[field].as_str().filter(|s| !s.is_empty()) {
            let path = dir.join(custom);
            return has_game_data(&path).then_some(path);
        }
    }
    if let Some(folder) = game_subdirectory(dir) {
        return Some(folder);
    }
    if local_dir(&dir.join("saves")) || local_file(&dir.join("options.txt")) {
        return Some(dir.to_owned());
    }
    if cfg["isolated"] == true || cfg["isIsolated"] == true || cfg["useGlobalMinecraft"] == false {
        return None;
    }
    if has_game_data(global) {
        return Some(global.to_owned());
    }
    local_dir(&dir.join("mods")).then(|| dir.to_owned())
}
