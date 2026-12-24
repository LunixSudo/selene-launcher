use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};

use super::{CommandResources, MAX_PATH, check_unlinked, layout::valid_part, regular};
use crate::loader::compare_versions;

#[derive(Deserialize)]
struct Level {
    #[serde(rename = "Data")]
    data: World,
}

#[derive(Default, Deserialize)]
struct World {
    #[serde(rename = "DataPacks")]
    packs: Option<Packs>,
    #[serde(rename = "CustomBossEvents", default)]
    bars: Ids,
}

#[derive(Deserialize)]
struct Packs {
    #[serde(rename = "Enabled")]
    enabled: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Saved<T> {
    data: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Scoreboard {
    #[serde(default)]
    objectives: Vec<Entry>,
    #[serde(default)]
    teams: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Entry {
    name: String,
    criteria_name: Option<String>,
}

impl Entry {
    fn valid(&self) -> bool {
        !self.name.is_empty()
            && self.name.len() <= 64
            && self
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
    }
}

#[derive(Default, Deserialize)]
#[serde(transparent)]
#[expect(
    clippy::zero_sized_map_values,
    reason = "Only the IDs are used. The NBT values are discarded."
)]
struct Ids(BTreeMap<String, IgnoredAny>);

#[derive(Deserialize)]
struct Storage {
    contents: Ids,
}

#[derive(Deserialize)]
struct RandomSequences {
    sequences: Ids,
}

fn read<T: DeserializeOwned>(root: &Path, relative: &str) -> Option<T> {
    read_bounded(root, relative, crate::saves::MAX_NBT_BYTES)
}

fn read_bounded<T: DeserializeOwned>(root: &Path, relative: &str, limit: u64) -> Option<T> {
    check_unlinked(root, Path::new(relative)).ok()?;
    let path = root.join(relative);
    if !regular(&path) {
        return None;
    }
    if path.metadata().ok()?.len() > limit {
        return None;
    }
    let bytes = crate::saves::read_nbt_limited(&path, limit).ok()?;
    let options = fastnbt::DeOpts::new().max_seq_len(4096);
    fastnbt::from_bytes_with_opts(&bytes, options).ok()
}

fn resource_id(id: &str) -> Option<&str> {
    let (namespace, name) = id.split_once(':')?;
    if id.len() > MAX_PATH || !valid_part(namespace) || !name.split('/').all(valid_part) {
        return None;
    }
    Some(if namespace == "minecraft" { name } else { id })
}

fn storage_files(world: &Path, namespaced: bool) -> impl Iterator<Item = (String, String)> + '_ {
    let path = Path::new("data");
    check_unlinked(world, path)
        .ok()
        .and_then(|()| std::fs::read_dir(world.join(path)).ok())
        .into_iter()
        .flatten()
        .take(1024)
        .filter_map(move |entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let (namespace, relative) = if namespaced {
                if !entry.file_type().ok()?.is_dir() || !valid_part(&name) {
                    return None;
                }
                let relative = format!("data/{name}/command_storage.dat");
                (name, relative)
            } else {
                let namespace = name
                    .strip_prefix("command_storage_")?
                    .strip_suffix(".dat")?;
                if !valid_part(namespace) {
                    return None;
                }
                (namespace.to_owned(), format!("data/{name}"))
            };
            if namespaced
                && (check_unlinked(world, Path::new(&relative)).is_err()
                    || !regular(&world.join(&relative)))
            {
                return None;
            }
            Some((namespace, relative))
        })
}

impl CommandResources {
    fn read_storage(&mut self, world: &Path, namespaced: bool) {
        const MAX_FILES: usize = 32;
        const MAX_FILE_BYTES: u64 = 1024 * 1024;
        let mut storage = BTreeSet::new();
        'files: for (namespace, relative) in storage_files(world, namespaced).take(MAX_FILES) {
            let Some(Saved { data }) =
                read_bounded::<Saved<Storage>>(world, &relative, MAX_FILE_BYTES)
            else {
                continue;
            };
            for key in data.contents.0.keys() {
                let id = format!("{namespace}:{key}");
                if let Some(name) = resource_id(&id) {
                    storage.insert(name.to_owned());
                }
                if storage.len() >= 1024 {
                    break 'files;
                }
            }
        }
        if !storage.is_empty() {
            self.registries.insert("storage", storage);
        }
    }

    fn register_ids(&mut self, kind: &'static str, keys: &Ids) {
        for name in keys.0.keys().filter_map(|s| resource_id(s)).take(1024) {
            self.registries
                .entry(kind)
                .or_default()
                .insert(name.to_owned());
        }
    }

    pub(super) fn read_names(&mut self, world: &Path, version: &str) -> Option<BTreeSet<String>> {
        let namespaced = compare_versions(version, "26.1").is_ge();
        let scoreboard = if namespaced {
            "data/minecraft/scoreboard.dat"
        } else {
            "data/scoreboard.dat"
        };
        if let Some(Saved { data }) = read::<Saved<Scoreboard>>(world, scoreboard) {
            for entry in data.objectives.into_iter().filter(Entry::valid).take(1024) {
                if entry.criteria_name.as_deref() == Some("trigger") {
                    self.registries
                        .entry("trigger")
                        .or_default()
                        .insert(entry.name.clone());
                }
                self.registries
                    .entry("objective")
                    .or_default()
                    .insert(entry.name);
            }
            for entry in data.teams.into_iter().filter(Entry::valid).take(1024) {
                self.registries
                    .entry("team")
                    .or_default()
                    .insert(entry.name);
            }
        }
        if compare_versions(version, "1.13").is_lt() {
            return None;
        }
        let level = read::<Level>(world, "level.dat")
            .map(|level| level.data)
            .unwrap_or_default();
        let bars = if namespaced {
            read::<Saved<Ids>>(world, "data/minecraft/custom_boss_events.dat")
                .map(|saved| saved.data)
                .unwrap_or_default()
        } else {
            level.bars
        };
        self.register_ids("bossbar", &bars);
        if compare_versions(version, "1.15").is_ge() {
            self.read_storage(world, namespaced);
        }
        if compare_versions(version, "1.20.2").is_ge() {
            let path = if namespaced {
                "data/minecraft/random_sequences.dat"
            } else {
                "data/random_sequences.dat"
            };
            if let Some(Saved { data }) = read::<Saved<RandomSequences>>(world, path) {
                self.register_ids("sequence", &data.sequences);
            }
        }
        level.packs.map(|packs| packs.enabled)
    }
}
