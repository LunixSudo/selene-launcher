use std::path::{Path, PathBuf};

use serde_json::Value;

use super::Profile;
use super::scan::{folder_name, json, local_dir, setting};
use crate::loader::{Loader, LoaderVersion};

fn identifier(value: &str) -> bool {
    value.len() <= 100
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && !value.ends_with('.')
        && !value.contains("..")
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-+".contains(&c))
}

pub(super) fn game_version(value: &str) -> bool {
    identifier(value)
        && (value.starts_with(|c: char| c.is_ascii_digit())
            || value.starts_with(['a', 'b'])
            || value.starts_with("rd-"))
        && value.bytes().any(|c| c.is_ascii_digit())
}

pub(super) fn loader_version(value: &str) -> bool {
    identifier(value) && value.as_bytes()[0].is_ascii_digit()
}

pub(super) fn loader_id(tag: &str) -> Option<Loader> {
    match tag.to_ascii_lowercase().as_str() {
        "fabric" | "fabric-loader" | "fabricloader" | "net.fabricmc.fabric-loader" => {
            Some(Loader::Fabric)
        }
        "quilt" | "quilt-loader" | "quiltloader" | "org.quiltmc.quilt-loader" => {
            Some(Loader::Quilt)
        }
        "forge" | "minecraftforge" | "net.minecraftforge" => Some(Loader::Forge),
        "neoforge" | "neo-forge" | "net.neoforged" | "net.neoforged.neoforge" => {
            Some(Loader::NeoForge)
        }
        _ => None,
    }
}

pub(super) fn profile(name: &str, game: &str, tag: &str, build: &str) -> Option<Profile> {
    if matches!(
        tag.to_ascii_lowercase().as_str(),
        "vanilla" | "minecraft" | "none" | ""
    ) {
        return Profile::new(name, game, None);
    }
    let loader = loader_id(tag)?;
    let build = build
        .strip_prefix(game)
        .and_then(|v| v.strip_prefix('-'))
        .unwrap_or(build);
    let build = build
        .strip_suffix(game)
        .and_then(|v| v.strip_suffix('-'))
        .unwrap_or(build);
    let version = match build {
        "latest" | "recommended" | "stable" => String::new(),
        _ => build.to_owned(),
    };
    Profile::new(name, game, Some(LoaderVersion { loader, version }))
}

pub(super) fn prism(dir: &Path) -> Option<Profile> {
    let name = setting(&dir.join("instance.cfg"), "name").filter(|s| !s.is_empty());
    let name = name.as_deref().unwrap_or(folder_name(dir)?);
    let pack = json(&dir.join("mmc-pack.json"))?;
    let mut game = None;
    let mut loader = None;
    for component in pack["components"].as_array()? {
        let uid = component["uid"].as_str()?;
        if uid == "net.minecraft" {
            game = component["version"].as_str();
        } else if loader_id(uid).is_some() {
            if loader.is_some() {
                return None;
            }
            loader = Some((uid, component["version"].as_str()?));
        } else if uid.contains("liteloader") || uid.ends_with("-loader") {
            return None;
        }
    }
    let (tag, build) = loader.unwrap_or(("vanilla", ""));
    profile(name, game?, tag, build)
}

pub(super) fn instance(launcher: &str, dir: &Path) -> Option<(Profile, PathBuf)> {
    let fallback = folder_name(dir)?;
    let data = match launcher {
        "CurseForge" => curseforge(&json(&dir.join("minecraftinstance.json"))?, fallback)?,
        "ATLauncher" => atlauncher(&json(&dir.join("instance.json"))?, fallback)?,
        "GDLauncher" if local_dir(&dir.join("instance")) => {
            let config = json(&dir.join("instance.json"))?;
            return Some((carbon(&config, fallback)?, dir.join("instance")));
        }
        "GDLauncher" => {
            let config = json(&dir.join("config.json"))?;
            let loader = &config["loader"];
            profile(
                fallback,
                loader["mcVersion"].as_str()?,
                loader["loaderType"].as_str()?,
                loader["loaderVersion"].as_str().unwrap_or_default(),
            )?
        }
        _ => return None,
    };
    Some((data, dir.to_owned()))
}

fn curseforge(config: &Value, fallback: &str) -> Option<Profile> {
    let name = config["name"].as_str().unwrap_or(fallback);
    let version = config["gameVersion"]
        .as_str()
        .or_else(|| config["minecraftVersion"].as_str())?;
    if config["baseModLoader"].is_null() {
        return Profile::new(name, version, None);
    }
    let id = config["baseModLoader"]["name"].as_str()?;
    let (tag, build) = id.split_once('-')?;
    profile(name, version, tag, build)
}

fn atlauncher(config: &Value, fallback: &str) -> Option<Profile> {
    let launcher = &config["launcher"];
    let name = launcher["name"].as_str().unwrap_or(fallback);
    let version = config["id"].as_str()?;
    let loader = &launcher["loaderVersion"];
    if loader.is_null() {
        return Profile::new(name, version, None);
    }
    profile(
        name,
        version,
        loader["type"].as_str()?,
        loader["version"].as_str()?,
    )
}

fn carbon(config: &Value, fallback: &str) -> Option<Profile> {
    let name = config["name"].as_str().unwrap_or(fallback);
    let version = &config["game_configuration"]["version"];
    let game = version["release"].as_str()?;
    if version["modloaders"].is_null() {
        return Profile::new(name, game, None);
    }
    let loaders = version["modloaders"].as_array()?;
    match loaders.as_slice() {
        [] => Profile::new(name, game, None),
        [loader] => profile(
            name,
            game,
            loader["type"].as_str()?,
            loader["version"].as_str()?,
        ),
        _ => None,
    }
}
