use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tokio::sync::OwnedMutexGuard;

use crate::loader::LoaderVersion;
use crate::{Error, Result};

mod fixer;
pub mod migration;

pub use fixer::LegacyFixer;

const CONFIG_FILE: &str = "instance.json";
const GAME_DIR: &str = "minecraft";
const CLASS_ARCHIVE_FILE: &str = "classes.jsa";

/// A separate game folder with its own version, worlds, mods and settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub loader: Option<LoaderVersion>,
    pub created_at: Timestamp,
    #[serde(default)]
    pub last_played: Option<Timestamp>,
    #[serde(default)]
    pub max_memory_mb: Option<u32>,
    /// Built-in icon name. `None` uses the default icon.
    #[serde(default)]
    pub icon: Option<String>,
    /// Built-in cover gradient. With `None`, the instance ID determines the gradient.
    #[serde(default)]
    pub cover: Option<String>,
    /// Total time spent in the game.
    #[serde(default)]
    pub play_seconds: u64,
    /// Minecraft processes started on this machine, grouped by UTC month and game version.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub game_launches: BTreeMap<String, BTreeMap<String, u64>>,
    /// Lets the launcher choose JVM flags in place of `java_args`.
    #[serde(default = "enabled")]
    pub auto_java_args: bool,
    /// Extra JVM arguments, separated by spaces.
    #[serde(default)]
    pub java_args: String,
    /// Overrides the Java runtime Mojang supplies for this version.
    #[serde(default)]
    pub java_path: Option<PathBuf>,
    /// The instance's group on the home screen.
    #[serde(default)]
    pub group: Option<String>,
    /// Catalog modpack used to create this instance.
    #[serde(default)]
    pub pack: Option<PackOrigin>,
    /// Opaque source identifier for imports from other launchers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    imported_from: Option<String>,
}

impl Instance {
    fn check_created(&self, created_at: Timestamp) -> Result<()> {
        if self.created_at != created_at {
            return Err(Error::UnknownInstance(self.id.clone()));
        }
        Ok(())
    }

    pub fn ensure_pack_ready(&self) -> Result<()> {
        if self
            .pack
            .as_ref()
            .is_some_and(|pack| pack.installing.is_some())
        {
            return Err(Error::PackIncomplete);
        }
        Ok(())
    }

    pub fn record_game_start(&mut self, version: String, started: Timestamp) {
        self.last_played = Some(started);
        let launches = self
            .game_launches
            .entry(started.strftime("%Y-%m").to_string())
            .or_default()
            .entry(version)
            .or_default();
        *launches = launches.saturating_add(1);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackSource {
    Modrinth,
    Curseforge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackOrigin {
    pub source: PackSource,
    pub project_id: String,
    pub version_id: String,
    pub version_name: String,
    /// Track add-ons installed by the pack. Updates can then remove dropped files and leave the
    /// player's additions alone.
    #[serde(default)]
    pub addons: Vec<String>,
    /// Version currently being installed. If this is still set on startup, resume the interrupted
    /// install.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installing: Option<String>,
}

/// Each instance lives in `root/<id>/` with its config and a `minecraft` folder.
#[derive(Debug, Clone)]
pub struct Instances {
    root: PathBuf,
}

impl Instances {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    async fn writer(&self, id: &str) -> Result<OwnedMutexGuard<()>> {
        let id = checked_id(id)?;
        Ok(crate::fs::lock_directory(&self.game_dir(id)).await)
    }

    pub fn game_dir(&self, id: &str) -> PathBuf {
        self.root.join(id).join(GAME_DIR)
    }

    /// Java caches classes loaded by this instance here. Keep the cache outside the game folder so
    /// copies and exported packs leave it behind.
    pub fn class_archive(&self, id: &str) -> PathBuf {
        self.root.join(id).join(CLASS_ARCHIVE_FILE)
    }

    /// Checks whether `id` names an existing instance. Reject anything from the UI that isn't a
    /// single folder name before building a path.
    pub fn exists(&self, id: &str) -> bool {
        is_valid_id(id) && self.root.join(id).join(CONFIG_FILE).is_file()
    }

    /// Lists readable instances by most recent play time. Skips broken configs.
    pub async fn list(&self) -> Result<Vec<Instance>> {
        let mut entries = match fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(Error::io(&self.root, err)),
        };

        let mut instances = Vec::new();
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|err| Error::io(&self.root, err))?
        {
            if let Some(instance) = read_config(&entry.path()).await {
                instances.push(instance);
            }
        }
        instances.sort_by(|a, b| {
            b.last_played
                .cmp(&a.last_played)
                .then(b.created_at.cmp(&a.created_at))
        });
        Ok(instances)
    }

    pub async fn get(&self, id: &str) -> Option<Instance> {
        if !is_valid_id(id) {
            return None;
        }
        read_config(&self.root.join(id)).await
    }

    pub(crate) fn check_game_path(&self, id: &str) -> Result<()> {
        crate::fs::check_unlinked(&self.root, &Path::new(checked_id(id)?).join(GAME_DIR))
    }

    /// Resolve the instance ID from the UI before accessing its files.
    pub fn checked_game_dir(&self, id: &str) -> Result<PathBuf> {
        if !self.exists(id) {
            return Err(Error::UnknownInstance(id.to_owned()));
        }
        Ok(self.game_dir(id))
    }

    pub async fn require(&self, id: &str) -> Result<Instance> {
        self.get(id)
            .await
            .ok_or_else(|| Error::UnknownInstance(id.to_owned()))
    }

    pub async fn require_created(&self, id: &str, created_at: Timestamp) -> Result<Instance> {
        let instance = self.require(id).await?;
        instance.check_created(created_at)?;
        Ok(instance)
    }

    pub async fn create(
        &self,
        name: &str,
        version: &str,
        loader: Option<LoaderVersion>,
    ) -> Result<Instance> {
        self.create_with_pack(name, version, loader, None).await
    }

    pub(crate) async fn create_with_pack(
        &self,
        name: &str,
        version: &str,
        loader: Option<LoaderVersion>,
        pack: Option<PackOrigin>,
    ) -> Result<Instance> {
        let mut instance = self.new_config(name, version, loader).await?;
        instance.pack = pack;
        self.save_new(instance, |_| Ok(())).await
    }

    async fn new_config(
        &self,
        name: &str,
        version: &str,
        loader: Option<LoaderVersion>,
    ) -> Result<Instance> {
        if let Some(loader) = &loader {
            loader.check_game(version)?;
        }
        Ok(Instance {
            id: self.free_id(name).await?,
            name: name.trim().to_owned(),
            version: version.to_owned(),
            loader,
            created_at: Timestamp::now(),
            last_played: None,
            max_memory_mb: None,
            icon: None,
            cover: None,
            play_seconds: 0,
            game_launches: BTreeMap::new(),
            auto_java_args: true,
            java_args: String::new(),
            java_path: None,
            group: None,
            pack: None,
            imported_from: None,
        })
    }

    /// Write the config last so the library never lists a partial copy.
    async fn save_new<G>(
        &self,
        mut instance: Instance,
        populate: impl FnOnce(&Path) -> Result<G> + Send + 'static,
    ) -> Result<Instance> {
        let target = self.root.join(checked_id(&instance.id)?);
        let root = self.root.clone();
        tokio::task::spawn_blocking(move || {
            let game = target.join(GAME_DIR);
            let write = || -> Result<()> {
                std::fs::create_dir(&game).map_err(|err| Error::io(&game, err))?;
                let _guard = populate(&game)?;
                let _names = reserve_name(&root, &mut instance)?;
                crate::fs::write_atomic_blocking(
                    &target.join(CONFIG_FILE),
                    &serde_json::to_vec_pretty(&instance)?,
                )
            };
            if let Err(err) = write() {
                if let Err(cleanup) = std::fs::remove_dir_all(&target) {
                    log::warn!(
                        "could not clean up incomplete instance {}: {cleanup}",
                        target.display()
                    );
                }
                return Err(err);
            }
            Ok(instance)
        })
        .await
        .map_err(|err| Error::io(&self.root, std::io::Error::other(err)))?
    }

    /// Read the latest settings under the write lock. The user may have made several changes during
    /// a download or game session.
    pub(crate) async fn edit(
        &self,
        id: &str,
        change: impl FnOnce(&mut Instance) -> Result<()>,
    ) -> Result<Instance> {
        self.edit_if_changed(id, |instance| {
            change(instance)?;
            Ok(true)
        })
        .await
    }

    pub(crate) async fn edit_created(
        &self,
        id: &str,
        created_at: Timestamp,
        change: impl FnOnce(&mut Instance) -> Result<()>,
    ) -> Result<Instance> {
        self.edit(id, |instance| {
            instance.check_created(created_at)?;
            change(instance)
        })
        .await
    }

    pub(crate) async fn edit_if_changed(
        &self,
        id: &str,
        change: impl FnOnce(&mut Instance) -> Result<bool>,
    ) -> Result<Instance> {
        self.edit_and_save(id, change, crate::fs::write_atomic_blocking)
            .await
    }

    pub(crate) async fn edit_and_save(
        &self,
        id: &str,
        change: impl FnOnce(&mut Instance) -> Result<bool>,
        save: impl FnOnce(&Path, &[u8]) -> Result<()> + Send + 'static,
    ) -> Result<Instance> {
        let writer = self.writer(id).await?;
        let mut current = self.require(id).await?;
        let old_name = current.name.clone();
        if !change(&mut current)? {
            return Ok(current);
        }
        let root = self.root.clone();
        let path = root.join(id).join(CONFIG_FILE);
        tokio::task::spawn_blocking(move || {
            // If the command is canceled during a rename, keep the next writer waiting until the
            // rename finishes.
            let _writer = writer;
            let _names = (old_name != current.name)
                .then(|| reserve_name(&root, &mut current))
                .transpose()?;
            save(&path, &serde_json::to_vec_pretty(&current)?)?;
            Ok(current)
        })
        .await
        .map_err(|err| Error::io(self.root.join(id), std::io::Error::other(err)))?
    }

    pub async fn set_memory(
        &self,
        id: &str,
        created_at: Timestamp,
        amount: Option<u32>,
        total_mb: u64,
    ) -> Result<Instance> {
        let max = crate::memory::max_mb(total_mb);
        let min = u32::try_from(crate::memory::MIN_MB).unwrap_or(max);
        self.edit_created(id, created_at, |instance| {
            instance.max_memory_mb = amount.map(|mb| mb.clamp(min.min(max), max));
            Ok(())
        })
        .await
    }

    pub async fn update_card(
        &self,
        id: &str,
        created_at: Timestamp,
        name: &str,
        icon: Option<String>,
        cover: Option<String>,
        group: Option<String>,
    ) -> Result<Instance> {
        self.edit_created(id, created_at, |instance| {
            let name = name.trim();
            if !name.is_empty() {
                name.clone_into(&mut instance.name);
            }
            instance.icon = icon;
            instance.cover = cover;
            instance.group = group
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty());
            Ok(())
        })
        .await
    }

    pub async fn set_launch_options(
        &self,
        id: &str,
        created_at: Timestamp,
        auto_java_args: bool,
        java_args: &str,
        java_path: Option<PathBuf>,
    ) -> Result<Instance> {
        if !auto_java_args {
            crate::launch::manual_args(java_args)?;
        }
        self.edit_created(id, created_at, |instance| {
            instance.auto_java_args = auto_java_args;
            java_args.trim().clone_into(&mut instance.java_args);
            instance.java_path = java_path.filter(|path| !path.as_os_str().is_empty());
            Ok(())
        })
        .await
    }

    pub async fn record_start(
        &self,
        id: &str,
        version: String,
        started: Timestamp,
    ) -> Result<Instance> {
        self.edit(id, |instance| {
            instance.record_game_start(version, started);
            Ok(())
        })
        .await
    }

    pub async fn add_play_time(&self, id: &str, seconds: u64) -> Result<()> {
        self.edit(id, |instance| {
            instance.play_seconds = instance.play_seconds.saturating_add(seconds);
            Ok(())
        })
        .await?;
        Ok(())
    }

    /// Copies an instance with its mods, worlds and settings under a new name.
    pub async fn duplicate(&self, id: &str, created_at: Timestamp, name: &str) -> Result<Instance> {
        let writer = self.writer(id).await?;
        let source = self.game_dir(id);
        let mut instance = self.require_created(id, created_at).await?;
        instance.ensure_pack_ready()?;
        self.check_game_path(id)?;
        instance.id = self.free_id(name).await?;
        name.trim().clone_into(&mut instance.name);
        instance.created_at = Timestamp::now();
        instance.last_played = None;
        instance.play_seconds = 0;
        instance.game_launches.clear();
        instance.imported_from = None;
        self.save_new(instance, move |game| {
            copy_dir(&source, game)?;
            Ok(writer)
        })
        .await
    }

    /// A folder can reappear under the same ID while the confirmation is open. Hold the write guard
    /// until the OS releases the directory.
    pub async fn recycle(
        &self,
        id: &str,
        created_at: Timestamp,
        recycle: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static,
    ) -> Result<()> {
        let writer = self.writer(id).await?;
        crate::fs::check_unlinked(&self.root, &Path::new(id).join(CONFIG_FILE))?;
        self.require_created(id, created_at).await?;
        let path = self.root.join(id);
        tokio::task::spawn_blocking(move || {
            let _writer = writer;
            recycle(&path).map_err(|err| Error::io(path, err))
        })
        .await
        .map_err(|err| Error::io(self.root.join(id), std::io::Error::other(err)))?
    }

    /// Creates an empty folder for `name` and returns its ID. Creating the folder claims the ID
    /// even when two instances are created at once.
    async fn free_id(&self, name: &str) -> Result<String> {
        fs::create_dir_all(&self.root)
            .await
            .map_err(|err| Error::io(&self.root, err))?;
        let base = slug(name);
        let mut id = base.clone();
        let mut suffix = 2;
        loop {
            let path = self.root.join(&id);
            match fs::create_dir(&path).await {
                Ok(()) => return Ok(id),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    id = format!("{base}-{suffix}");
                    suffix += 1;
                }
                Err(err) => return Err(Error::io(&path, err)),
            }
        }
    }
}

/// Instance IDs are folder names generated by [`slug`]. Each must be a single plain path component.
fn is_valid_id(id: &str) -> bool {
    crate::fs::is_plain_name(id)
}

fn checked_id(id: &str) -> Result<&str> {
    if is_valid_id(id) {
        Ok(id)
    } else {
        Err(Error::io(
            id,
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "not an instance id"),
        ))
    }
}

// Only lock out other writers while choosing the final name and writing the config.
fn reserve_name(root: &Path, instance: &mut Instance) -> Result<OwnedMutexGuard<()>> {
    #[derive(Deserialize)]
    struct Title {
        name: String,
    }

    let guard = crate::fs::lock_directory_blocking(root);
    let mut names = Vec::new();
    for entry in std::fs::read_dir(root).map_err(|e| Error::io(root, e))? {
        let entry = entry.map_err(|e| Error::io(root, e))?;
        if entry.file_name() == instance.id.as_str() || !entry.file_type().is_ok_and(|t| t.is_dir())
        {
            continue;
        }
        let path = entry.path().join(CONFIG_FILE);
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && !crate::fs::is_link(&m))
            && let Ok(file) = std::fs::File::open(path)
            && let Ok(bytes) = crate::fs::read_limited(file, 1024 * 1024)
            && let Ok(title) = serde_json::from_slice::<Title>(&bytes)
        {
            names.push(title.name);
        }
    }
    instance.name = crate::labels::unique(&instance.name, names.iter().map(String::as_str));
    Ok(guard)
}

/// The folder name is the ID. A folder copied by hand counts as a separate instance.
async fn read_config(dir: &Path) -> Option<Instance> {
    let bytes = fs::read(dir.join(CONFIG_FILE)).await.ok()?;
    let mut instance: Instance = serde_json::from_slice(&bytes).ok()?;
    dir.file_name()?.to_str()?.clone_into(&mut instance.id);
    Some(instance)
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).map_err(|err| Error::io(to, err))?;
    let entries = match std::fs::read_dir(from) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(Error::io(from, err)),
    };
    for entry in entries {
        let entry = entry.map_err(|err| Error::io(from, err))?;
        let path = entry.path();
        let target = to.join(entry.file_name());
        let meta = entry.metadata().map_err(|err| Error::io(&path, err))?;
        if crate::fs::is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            copy_dir(&path, &target)?;
        } else if meta.is_file() && entry.file_name() != "session.lock" {
            std::fs::copy(&path, &target).map_err(|err| Error::io(&path, err))?;
        }
    }
    Ok(())
}

/// A folder name that works across file systems.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars().flat_map(char::to_lowercase) {
        if slug.len() == 64 {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "instance".to_owned()
    } else if !crate::fs::portable_name(slug) {
        format!("instance-{slug}")
    } else {
        slug.to_owned()
    }
}

const fn enabled() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_safe_folder_names() {
        assert_eq!(slug("My Pack 1.21!"), "my-pack-1-21");
        assert_eq!(slug("  --Fabric  "), "fabric");
        assert_eq!(slug("Выживание"), "instance");
        assert_eq!(slug("CON"), "instance-con");
        assert_eq!(slug("LPT2"), "instance-lpt2");
        assert_eq!(slug(&"a".repeat(900)).len(), 64);
    }

    #[test]
    fn existing_instances_start_counting_games_from_their_next_launch() {
        let mut instance: Instance = serde_json::from_value(serde_json::json!({
            "name": "Old", "id": "old", "version": "1.21.4", "createdAt": "2025-01-01T00:00:00Z"
        }))
        .unwrap();
        assert!(instance.game_launches.is_empty());
        for (version, date) in [
            ("1.21.4", "2026-01-31T23:59:50Z"),
            ("1.21.4", "2026-02-01T00:00:01Z"),
            ("1.21.4", "2026-02-02T00:00:01Z"),
            ("1.12.2", "2026-02-03T00:00:01Z"),
        ] {
            instance.record_game_start(version.into(), date.parse().unwrap());
        }
        assert_eq!(instance.game_launches["2026-01"]["1.21.4"], 1);
        assert_eq!(instance.game_launches["2026-02"]["1.21.4"], 2);
        assert_eq!(instance.game_launches["2026-02"]["1.12.2"], 1);
    }

    #[tokio::test]
    async fn cancelling_a_file_edit_keeps_recycling_behind_the_writer() {
        let root = tempfile::tempdir().unwrap();
        let instances = Instances::new(root.path());
        let first = instances.create("One", "1.21.4", None).await.unwrap();
        let other = instances.create("Two", "1.21.4", None).await.unwrap();
        let game = instances.game_dir(&first.id);
        let (started, writing) = tokio::sync::oneshot::channel();
        let (release, released) = tokio::sync::oneshot::channel();
        let edit = tokio::spawn(async move {
            crate::mods::changes::edit(&game, move || {
                started.send(()).unwrap();
                released.blocking_recv().unwrap();
                Ok(())
            })
            .await
        });
        writing.await.unwrap();
        edit.abort();
        assert!(edit.await.unwrap_err().is_cancelled());
        let recycle = instances.recycle(&first.id, first.created_at, |path| {
            std::fs::remove_dir_all(path)
        });
        tokio::pin!(recycle);
        assert!(futures_util::poll!(&mut recycle).is_pending());
        instances.add_play_time(&other.id, 12).await.unwrap();
        assert!(instances.exists(&first.id));
        release.send(()).unwrap();
        recycle.await.unwrap();
        assert!(!instances.exists(&first.id));
        assert_eq!(instances.require(&other.id).await.unwrap().play_seconds, 12);
    }

    #[tokio::test]
    async fn other_instances_remain_writable_and_cancelled_waiters_leave_no_lock() {
        let dir = tempfile::tempdir().unwrap();
        let instances = Instances::new(dir.path());
        let first = instances.create("One", "1.21.4", None).await.unwrap();
        let second = instances.create("Two", "1.21.4", None).await.unwrap();
        let held = instances.writer(&first.id).await.unwrap();
        let clone = instances.clone();
        let queued = clone.add_play_time(&first.id, 100);
        assert!(futures_util::poll!(Box::pin(queued)).is_pending());
        instances.add_play_time(&second.id, 12).await.unwrap();
        drop(held);
        instances.add_play_time(&first.id, 5).await.unwrap();
        assert_eq!(instances.require(&first.id).await.unwrap().play_seconds, 5);
        assert_eq!(
            instances.require(&second.id).await.unwrap().play_seconds,
            12
        );
    }

    #[tokio::test]
    async fn creates_lists_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let instances = Instances::new(dir.path());

        let first = instances.create("Survival", "1.21.10", None).await.unwrap();
        let second = instances.create("Survival", "1.8.9", None).await.unwrap();
        assert_eq!(first.id, "survival");
        assert_eq!(second.id, "survival-2");
        assert!(instances.game_dir(&first.id).is_dir());

        let played = instances
            .record_start(
                &first.id,
                first.version.clone(),
                "2026-11-16T12:34:56.123456789Z".parse().unwrap(),
            )
            .await
            .unwrap();
        let listed = instances.list().await.unwrap();
        assert_eq!(listed, [played, second.clone()]);
        let stored = serde_json::to_value(&listed[0]).unwrap();
        assert_eq!(stored["lastPlayed"], "2026-11-16T12:34:56.123456789Z");

        instances
            .recycle(&second.id, second.created_at, |path| {
                std::fs::remove_dir_all(path)
            })
            .await
            .unwrap();
        assert_eq!(instances.list().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn stale_confirmation_never_recycles_a_recreated_instance() {
        let root = tempfile::tempdir().unwrap();
        let instances = Instances::new(root.path());
        let original = instances.create("Local", "1.21.4", None).await.unwrap();
        instances
            .recycle(&original.id, original.created_at, |path| {
                std::fs::remove_dir_all(path)
            })
            .await
            .unwrap();
        let replacement = instances.create("Local", "1.21.5", None).await.unwrap();
        assert_eq!(original.id, replacement.id);
        let result = instances
            .recycle(&original.id, original.created_at, |_| {
                panic!("unexpected removal")
            })
            .await;
        assert!(matches!(result, Err(Error::UnknownInstance(_))));
        assert_eq!(instances.list().await.unwrap(), [replacement]);
    }

    #[tokio::test]
    async fn a_failed_recycle_keeps_the_instance_and_the_player_world() {
        let root = tempfile::tempdir().unwrap();
        let instances = Instances::new(root.path().join("instances"));
        let instance = instances.create("Local", "1.21.4", None).await.unwrap();
        let saves = instances.game_dir(&instance.id).join("saves");
        std::fs::create_dir(&saves).unwrap();
        std::fs::write(saves.join("world"), b"kept").unwrap();
        let result = instances
            .recycle(&instance.id, instance.created_at, |_| {
                Err(std::io::ErrorKind::PermissionDenied.into())
            })
            .await;
        assert!(matches!(result, Err(Error::Io { .. })));
        assert_eq!(instances.require(&instance.id).await.unwrap(), instance);
        let bin = root.path().join("bin");
        let target = bin.clone();
        instances
            .recycle(&instance.id, instance.created_at, move |path| {
                std::fs::rename(path, target)
            })
            .await
            .unwrap();
        assert_eq!(instances.list().await.unwrap(), []);
        assert_eq!(
            std::fs::read(bin.join("minecraft/saves/world")).unwrap(),
            b"kept"
        );
    }

    #[tokio::test]
    async fn a_failed_copy_does_not_claim_the_destination_name() {
        let root = tempfile::tempdir().unwrap();
        let instances = Instances::new(root.path());
        let instance = instances.create("Local", "1.21.4", None).await.unwrap();
        let game = instances.game_dir(&instance.id);
        std::fs::remove_dir(&game).unwrap();
        std::fs::write(&game, b"not a directory").unwrap();
        assert!(
            instances
                .duplicate(&instance.id, instance.created_at, "Copy")
                .await
                .is_err()
        );
        assert_eq!(
            instances.create("Copy", "1.21.4", None).await.unwrap().id,
            "copy"
        );
    }

    #[tokio::test]
    async fn concurrent_copies_and_renames_keep_separate_titles() {
        let dir = tempfile::tempdir().unwrap();
        let instances = Instances::new(dir.path());
        let original = instances.create("Ночь", "1.21.4", None).await.unwrap();
        let (a, b) = tokio::join!(
            instances.duplicate(&original.id, original.created_at, "Ночь"),
            instances.create(" Ночь ", "1.21.4", None),
        );
        let a = a.unwrap();
        let b = b.unwrap();
        let mut names = [a.name.as_str(), b.name.as_str()];
        names.sort_unstable();
        assert_eq!(names, ["Ночь (2)", "Ночь (3)"]);
        let renamed = instances
            .update_card(&a.id, a.created_at, "НОЧЬ", None, None, None)
            .await
            .unwrap();
        assert_eq!(renamed.name, a.name.to_uppercase());
        assert_eq!(instances.require(&original.id).await.unwrap(), original);
        assert_eq!(instances.require(&b.id).await.unwrap(), b);
        assert_eq!(instances.require(&renamed.id).await.unwrap(), renamed);
    }

    #[tokio::test]
    async fn duplicates_with_files() {
        let dir = tempfile::tempdir().unwrap();
        let instances = Instances::new(dir.path());
        let original = instances.create("Survival", "1.21.10", None).await.unwrap();
        let mods = instances.game_dir(&original.id).join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium.jar"), b"jar").unwrap();

        let copy = instances
            .duplicate(&original.id, original.created_at, "Survival copy")
            .await
            .unwrap();
        assert_eq!(copy.id, "survival-copy");
        assert_eq!(copy.version, original.version);
        assert!(
            instances
                .game_dir(&copy.id)
                .join("mods/sodium.jar")
                .is_file()
        );
    }

    #[tokio::test]
    async fn refuses_ids_outside_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let instances = Instances::new(dir.path().join("instances"));
        instances.create("Survival", "1.21.10", None).await.unwrap();

        assert!(instances.exists("survival"));
        assert!(!instances.exists(".."));
        assert!(instances.get("../instances/survival").await.is_none());
        assert!(
            instances
                .recycle("..", Timestamp::now(), |_| panic!("unexpected removal"))
                .await
                .is_err()
        );
        assert!(dir.path().join("instances").is_dir());
    }

    #[tokio::test]
    async fn missing_root_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let instances = Instances::new(dir.path().join("none"));

        assert_eq!(instances.list().await.unwrap(), Vec::new());
    }
}
