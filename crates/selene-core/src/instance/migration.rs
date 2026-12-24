//! Local game profiles. The window selects an opaque id, never a filesystem path.

mod copy;
mod formats;
mod lunar;
mod minecraft;
mod modrinth;
mod removal;
mod scan;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::{Instance, Instances};
use crate::loader::{Loader, LoaderVersion};
use crate::{Error, Result};

pub use copy::{CopyProgress, Inventory};
pub use scan::Locations;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Discovery {
    pub instances: Vec<ExternalInstance>,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExternalInstance {
    pub id: String,
    launcher: &'static str,
    name: String,
    version: String,
    loader: Option<LoaderVersion>,
    imported: bool,
    shared: bool,
    #[serde(skip)]
    removable: Option<PathBuf>,
    #[serde(skip)]
    source: Source,
    #[serde(skip)]
    origin: String,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Source {
    game: PathBuf,
    dedicated: bool,
    // Lunar keeps a profile's mods separate from its shared worlds.
    mods: Option<PathBuf>,
}

struct Profile {
    name: String,
    version: String,
    loader: Option<LoaderVersion>,
}

impl Profile {
    fn new(name: &str, version: &str, loader: Option<LoaderVersion>) -> Option<Self> {
        let name = name.trim();
        if name.is_empty()
            || name.len() > 512
            || name.chars().any(char::is_control)
            || !formats::game_version(version)
            || loader
                .as_ref()
                .is_some_and(|l| !l.version.is_empty() && !formats::loader_version(&l.version))
        {
            return None;
        }
        Some(Self {
            name: name.into(),
            version: version.into(),
            loader,
        })
    }
}

impl ExternalInstance {
    /// Some launchers record the type of loader without pinning a specific build.
    pub fn unpinned_loader(&self) -> Option<(Loader, &str)> {
        self.loader
            .as_ref()
            .filter(|l| l.version.is_empty())
            .map(|l| (l.loader, self.version.as_str()))
    }
}

fn fingerprint(parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    URL_SAFE_NO_PAD.encode(hash.finalize())
}

impl Discovery {
    #[must_use]
    pub fn pending(mut self) -> Self {
        self.instances.retain(|item| !item.imported);
        self
    }

    fn add(&mut self, launcher: &'static str, profile: Profile, game: &Path) {
        self.add_instance(launcher, profile, game, None);
    }

    fn add_instance(
        &mut self,
        launcher: &'static str,
        profile: Profile,
        game: &Path,
        removable: Option<PathBuf>,
    ) {
        self.add_profile(
            launcher,
            profile,
            Source {
                game: game.to_owned(),
                dedicated: true,
                mods: None,
            },
            "",
            false,
            removable,
        );
    }

    fn add_profile(
        &mut self,
        launcher: &'static str,
        profile: Profile,
        source: Source,
        key: &str,
        shared: bool,
        removable: Option<PathBuf>,
    ) {
        let origin = fingerprint(&[
            launcher.as_bytes(),
            source.game.as_os_str().as_encoded_bytes(),
            source
                .mods
                .as_deref()
                .map_or(&[][..], |p| p.as_os_str().as_encoded_bytes()),
            key.as_bytes(),
        ]);
        let loader = profile.loader.as_ref();
        let id = fingerprint(&[
            origin.as_bytes(),
            profile.name.as_bytes(),
            profile.version.as_bytes(),
            loader.map_or("", |v| v.loader.id()).as_bytes(),
            loader.map_or("", |v| &v.version).as_bytes(),
        ]);
        self.instances.push(ExternalInstance {
            id,
            launcher,
            name: profile.name,
            version: profile.version,
            loader: profile.loader,
            imported: false,
            shared,
            removable,
            origin,
            source,
        });
    }

    fn finish(&mut self, installed: &[Instance]) {
        let imported: HashSet<_> = installed
            .iter()
            .filter_map(|i| i.imported_from.as_deref())
            .collect();
        let mut origins = HashSet::new();
        self.instances.retain(|i| origins.insert(i.origin.clone()));
        let mut uses = HashMap::new();
        for candidate in &self.instances {
            *uses
                .entry(scan::path_key(&candidate.source.game))
                .or_insert(0_u32) += 1;
        }
        for item in &mut self.instances {
            item.shared |= uses
                .get(&scan::path_key(&item.source.game))
                .is_some_and(|count| *count > 1);
            item.imported = imported.contains(item.origin.as_str());
        }
        removal::protect_shared(&mut self.instances);
        self.instances.sort_by(|a, b| {
            (a.launcher, &a.name, &a.version, &a.id).cmp(&(b.launcher, &b.name, &b.version, &b.id))
        });
    }

    /// Count directory entries without opening any saves. Shared game folders are measured once.
    pub fn measure(
        &self,
        mut report: impl FnMut(&str, Option<Inventory>) -> bool,
        stop: impl Fn() -> bool,
    ) {
        let mut measured = HashMap::new();
        for item in &self.instances {
            if stop() {
                break;
            }
            let mut inventory = *measured
                .entry(&item.source)
                .or_insert_with(|| copy::inventory(&item.source, &stop));
            if let Some(stats) = &mut inventory {
                stats.removable &= item.removable.is_some();
            }
            if !report(&item.id, inventory) {
                break;
            }
        }
    }
}

impl Instances {
    pub async fn import_external(
        &self,
        mut candidate: ExternalInstance,
        resolved_loader: Option<String>,
        available_bytes: Option<u64>,
        progress: impl FnMut(CopyProgress) + Send + 'static,
    ) -> Result<Instance> {
        if let Some(loader) = &mut candidate.loader
            && loader.version.is_empty()
        {
            loader.version = resolved_loader
                .filter(|v| formats::loader_version(v))
                .ok_or(Error::NoCompatibleVersion)?;
        }

        let guard = crate::fs::lock_directory(&self.root.join(".migration")).await;
        let installed = self.list().await?;
        if installed
            .iter()
            .any(|i| i.imported_from.as_ref() == Some(&candidate.origin))
        {
            return Err(Error::ContentChanged);
        }
        let name = unique_name(&candidate, &installed);
        let mut instance = self
            .new_config(&name, &candidate.version, candidate.loader)
            .await?;
        instance.imported_from = Some(candidate.origin);
        self.save_new(instance, move |game| {
            copy::transfer(&candidate.source, game, available_bytes, progress)?;
            Ok(guard)
        })
        .await
    }
}

fn unique_name(candidate: &ExternalInstance, installed: &[Instance]) -> String {
    let name = candidate.name.trim().to_lowercase();
    if installed
        .iter()
        .any(|i| i.name.trim().to_lowercase() == name)
    {
        format!("{} ({})", candidate.name, candidate.launcher)
    } else {
        candidate.name.clone()
    }
}

#[cfg(test)]
mod tests;
