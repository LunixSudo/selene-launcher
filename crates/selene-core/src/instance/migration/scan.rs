use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::{Discovery, Instance, formats, lunar, minecraft, modrinth};
use crate::fs::{is_link, portable_name, read_limited};

const MAX_METADATA: u64 = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

pub struct Locations {
    pub home: PathBuf,
    pub data: PathBuf,
    pub local: PathBuf,
    pub documents: PathBuf,
    pub selene: PathBuf,
}

impl Locations {
    pub(super) fn minecraft(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.data.join("minecraft")
        } else if cfg!(windows) {
            self.data.join(".minecraft")
        } else {
            self.home.join(".minecraft")
        }
    }

    pub fn discover(&self, installed: &[Instance]) -> Discovery {
        let mut found = Discovery::default();
        let global = self.minecraft();
        minecraft::scan(&global, &mut found);

        let mut seen = HashSet::new();
        for base in [&self.data, &self.local, &self.home, &self.documents] {
            if !seen.insert(base) {
                continue;
            }
            for (name, dir, config) in [
                ("Prism Launcher", "PrismLauncher", "prismlauncher.cfg"),
                ("MultiMC", "MultiMC", "multimc.cfg"),
                ("PolyMC", "PolyMC", "polymc.cfg"),
            ] {
                prism(&base.join(dir), name, config, &mut found);
            }
            for (dir, launcher) in [
                ("ATLauncher/instances", "ATLauncher"),
                ("curseforge/minecraft/Instances", "CurseForge"),
                ("Curse/Minecraft/Instances", "CurseForge"),
                ("gdlauncher_next/instances", "GDLauncher"),
            ] {
                instances(&base.join(dir), launcher, &mut found);
            }
            carbon(&base.join("gdlauncher_carbon"), &mut found);
        }
        #[cfg(target_os = "linux")]
        prism(
            &self
                .home
                .join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher"),
            "Prism Launcher",
            "prismlauncher.cfg",
            &mut found,
        );
        for dir in ["ModrinthApp", "com.modrinth.theseus"] {
            modrinth::scan(&self.data.join(dir), &mut found);
        }
        for dir in [
            self.home.join(".lunarclient"),
            self.data.join(".lunarclient"),
            self.data.join("Lunar Client"),
        ] {
            lunar::scan(&dir, &global, &mut found);
        }
        #[cfg(target_os = "linux")]
        lunar::scan(
            &self
                .home
                .join(".var/app/com.lunarclient.LunarClient/.lunarclient"),
            &global,
            &mut found,
        );
        let protected =
            [&self.selene, &self.data.join("SeleneLauncher")].map(|path| path_key(path));
        found.instances.retain(|item| {
            std::iter::once(&item.source.game)
                .chain(&item.source.mods)
                .chain(&item.removable)
                .all(|path| {
                    let path = path_key(path);
                    !protected
                        .iter()
                        .any(|root| path.starts_with(root) || root.starts_with(&path))
                })
        });
        found.finish(installed);
        found
    }
}

pub(super) fn path_key(path: &Path) -> PathBuf {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    if cfg!(any(windows, target_os = "macos")) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path
    }
}

fn instances(dir: &Path, launcher: &'static str, found: &mut Discovery) {
    for path in subdirs(dir, &mut found.skipped) {
        if let Some((profile, game)) = formats::instance(launcher, &path) {
            let removable = matches!(launcher, "CurseForge" | "ATLauncher").then_some(path);
            found.add_instance(launcher, profile, &game, removable);
        } else {
            found.skipped += 1;
        }
    }
}

fn carbon(root: &Path, found: &mut Discovery) {
    if !local_dir(root) {
        return;
    }
    let runtime = text(&root.join("runtime_path_override"))
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| root.join("data"));
    instances(&runtime.join("instances"), "GDLauncher", found);
}

fn prism(root: &Path, launcher: &'static str, config: &str, scan: &mut Discovery) {
    if !local_dir(root) {
        return;
    }
    let folder = setting(&root.join(config), "InstanceDir")
        .filter(|s| !s.is_empty())
        .map_or_else(|| root.join("instances"), |s| root.join(s));
    for path in subdirs(&folder, &mut scan.skipped) {
        let Some(profile) = formats::prism(&path) else {
            scan.skipped += 1;
            continue;
        };
        let Some(game) = game_subdirectory(&path) else {
            scan.skipped += 1;
            continue;
        };
        let removable = (folder == root.join("instances")).then_some(path);
        scan.add_instance(launcher, profile, &game, removable);
    }
}

pub(super) fn game_subdirectory(path: &Path) -> Option<PathBuf> {
    ["minecraft", ".minecraft"]
        .map(|dir| path.join(dir))
        .into_iter()
        .find(|p| local_dir(p))
}

pub(super) fn has_game_data(path: &Path) -> bool {
    local_dir(path)
        && [
            "options.txt",
            "saves",
            "mods",
            "resourcepacks",
            "shaderpacks",
            "config",
            "screenshots",
            "servers.dat",
        ]
        .iter()
        .any(|name| fs::symlink_metadata(path.join(name)).is_ok_and(|m| !is_link(&m)))
}

pub(super) fn setting(path: &Path, key: &str) -> Option<String> {
    text(path)?.lines().find_map(|line| {
        let (field, value) = line.split_once('=')?;
        field
            .trim()
            .eq_ignore_ascii_case(key)
            .then(|| value.trim().trim_matches('"').replace("\\\\", "\\"))
    })
}

pub(super) fn json(path: &Path) -> Option<Value> {
    serde_json::from_str(text(path)?.trim_start_matches('\u{feff}')).ok()
}

fn text(path: &Path) -> Option<String> {
    if !local_file(path) {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_METADATA {
        return None;
    }
    String::from_utf8(read_limited(file, MAX_METADATA).ok()?).ok()
}

pub(super) fn folder_name(dir: &Path) -> Option<&str> {
    dir.file_name()?.to_str().filter(|s| portable_name(s))
}

pub(super) fn subdirs(dir: &Path, skipped: &mut usize) -> Vec<PathBuf> {
    if !local_dir(dir) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(dir) else {
        *skipped += 1;
        return Vec::new();
    };
    let mut folders = Vec::new();
    for (n, item) in entries.enumerate() {
        if n >= MAX_ENTRIES {
            *skipped += 1;
            break;
        }
        let Ok(entry) = item else {
            *skipped += 1;
            continue;
        };
        let Ok(metadata) = entry.metadata() else {
            *skipped += 1;
            continue;
        };
        if metadata.is_dir() && !is_link(&metadata) && folder_name(&entry.path()).is_some() {
            folders.push(entry.path());
        }
    }
    folders
}

// A launcher can specify an absolute folder. Reject remote shares, upward traversal
// and directory junctions before probing any of its contents.
fn local(path: &Path) -> Option<fs::Metadata> {
    if !path.is_absolute() || path.parent().is_none() {
        return None;
    }
    for part in path.components() {
        match part {
            Component::RootDir => {}
            Component::Normal(name) if name.to_str().is_some_and(portable_name) => {}
            #[cfg(windows)]
            Component::Prefix(prefix)
                if matches!(
                    prefix.kind(),
                    std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)
                ) => {}
            _ => return None,
        }
    }
    let mut result = None;
    for ancestor in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let meta = fs::symlink_metadata(ancestor).ok()?;
        if is_link(&meta) {
            return None;
        }
        result = Some(meta);
    }
    result
}

pub(super) fn local_dir(path: &Path) -> bool {
    local(path).is_some_and(|m| m.is_dir())
}

pub(super) fn local_file(path: &Path) -> bool {
    local(path).is_some_and(|m| m.is_file())
}
