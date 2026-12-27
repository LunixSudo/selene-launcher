//! Read world metadata, resource names and macro parameters without unpacking the files.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::Path;

use serde::Serialize;
use zip::ZipArchive;

use super::workspace::level_folder;
use crate::fs::{check_unlinked, is_link};
use crate::loader::compare_versions;
mod layout;
mod macros;
mod world;
use layout::{Layout, valid_part};

const MAX_PACKS: usize = 256;
const MAX_ENTRIES: usize = 32_768;
const MAX_IDS: usize = 8192;
const MAX_PATH: usize = 256;
const MAX_ARCHIVE: u64 = 64 * 1024 * 1024;

#[derive(Default, Debug, Serialize)]
pub struct CommandResources {
    pub registries: BTreeMap<&'static str, BTreeSet<String>>,
    pub packs: BTreeMap<String, Option<bool>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, BTreeSet<String>>,
}

fn regular(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|meta| meta.is_file() && !is_link(&meta))
}

struct Index {
    data: CommandResources,
    layout: Layout,
    remaining: usize,
    ids: usize,
    macros: Option<macros::Budget>,
}

impl Index {
    fn full(&self) -> bool {
        self.remaining == 0 || self.ids >= MAX_IDS
    }

    fn record(&mut self, path: &str, size: u64) -> Option<String> {
        let (kind, name) = self.layout.entry(path)?;
        let names = self.data.registries.entry(kind).or_default();
        if kind != "function" || name.starts_with('#') || self.macros.is_none() {
            self.ids += usize::from(names.insert(name));
            return None;
        }
        // Pack priority can change. Two functions with the same name can take different arguments.
        if !names.insert(name.clone()) {
            self.data.parameters.remove(&name);
            return None;
        }
        self.ids += 1;
        self.macros.as_mut()?.reserve(size).then_some(name)
    }

    fn folder(&mut self, root: &Path, prefix: &str, depth: u8) {
        if self.full()
            || depth >= 18
            || !root
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir() && !is_link(&m))
        {
            return;
        }
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        for entry in entries {
            if self.full() {
                break;
            }
            self.remaining -= 1;
            let Ok(entry) = entry else { continue };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !valid_part(&name) || prefix.len() + name.len() > MAX_PATH {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if is_link(&meta) {
                continue;
            }
            if meta.is_dir() {
                self.folder(&entry.path(), &format!("{prefix}{name}/"), depth + 1);
            } else if meta.is_file()
                && let Some(id) = self.record(&format!("{prefix}{name}"), meta.len())
                && let Some(keys) = macros::from_file(&entry.path(), meta.len())
            {
                self.data.parameters.insert(id, keys);
            }
        }
    }

    fn archive(&mut self, zip: &mut ZipArchive<File>) {
        for index in 0..zip.len() {
            if self.full() {
                break;
            }
            self.remaining -= 1;
            if let Ok(entry) = zip.by_index_data(index)
                && entry.is_file()
                && !entry.is_symlink()
                && let Ok(name) = entry.name()
                && let Some(relative) = name.strip_prefix("data/")
                && let Some(id) = self.record(relative, entry.size())
                && entry.compressed_size() <= 128 * 1024
                && let Ok(file) = zip.by_index(index)
                && let Some(keys) = macros::from_archive(file)
            {
                self.data.parameters.insert(id, keys);
            }
        }
    }

    fn pack(&mut self, path: &Path, enabled: Option<&BTreeSet<String>>) {
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            return;
        };
        if name.starts_with('.')
            || name.len() > MAX_PATH
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || " ._-()".contains(c))
        {
            return;
        }
        let Ok(meta) = path.symlink_metadata() else {
            return;
        };
        if is_link(&meta) {
            return;
        }
        let archive = if meta.is_dir() && regular(&path.join("pack.mcmeta")) {
            None
        } else if meta.is_file()
            && meta.len() <= MAX_ARCHIVE
            && path.extension().is_some_and(|s| s == "zip")
        {
            let Ok(zip) = crate::archive::open(path) else {
                return;
            };
            if !zip
                .index_for_name("pack.mcmeta")
                .and_then(|ix| zip.by_index_data(ix).ok())
                .is_some_and(|f| f.is_file())
            {
                return;
            }
            Some(zip)
        } else {
            return;
        };
        let id = format!("file/{name}");
        let active = enabled.map(|set| set.contains(&id));
        self.data.packs.insert(id, active);
        if active == Some(false) {
            return;
        }
        if let Some(mut zip) = archive {
            self.archive(&mut zip);
        } else {
            self.folder(&path.join("data"), "", 0);
        }
    }
}

pub fn command_resources(dir: &Path, version: &str) -> CommandResources {
    let mut data = CommandResources::default();
    let Ok(world) = level_folder(dir) else {
        return data;
    };
    if compare_versions(version, "1.5").is_lt() || check_unlinked(dir, Path::new(&world)).is_err() {
        return data;
    }
    let enabled = data.read_names(&dir.join(&world), version);
    let Some(layout) = Layout::for_version(version) else {
        return data;
    };
    let folder = if layout == Layout::WorldFunctions {
        "data/functions"
    } else {
        "datapacks"
    };
    let relative = Path::new(&world).join(folder);
    if check_unlinked(dir, &relative).is_err() {
        return data;
    }
    let path = dir.join(relative);
    let mut index = Index {
        data,
        layout,
        remaining: MAX_ENTRIES,
        ids: 0,
        macros: (enabled.is_some() && compare_versions(version, "1.20.2").is_ge())
            .then(macros::Budget::default),
    };
    if layout == Layout::WorldFunctions {
        index.folder(&path, "", 0);
    } else if let Ok(packs) = fs::read_dir(path) {
        for file in packs.take(MAX_PACKS).flatten() {
            if index.full() {
                break;
            }
            index.pack(&file.path(), enabled.as_ref());
        }
    }
    index.data
}

#[cfg(test)]
mod tests;
