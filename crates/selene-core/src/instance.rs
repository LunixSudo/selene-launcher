use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::loader::LoaderVersion;
use crate::{Error, Result};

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
    /// Name of one of the launcher's built-in icons; `None` shows the default.
    #[serde(default)]
    pub icon: Option<String>,
    /// Name of one of the launcher's built-in cover gradients; `None` picks one from the id.
    #[serde(default)]
    pub cover: Option<String>,
    /// Total time spent in the game.
    #[serde(default)]
    pub play_seconds: u64,
    /// Minecraft processes started on this machine, grouped by UTC month and game version.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub game_launches: BTreeMap<String, BTreeMap<String, u64>>,
    /// Lets the launcher pick tuned JVM arguments instead of `java_args`.
    #[serde(default = "enabled")]
    pub auto_java_args: bool,
    /// Extra JVM arguments, separated by spaces.
    #[serde(default)]
    pub java_args: String,
    /// Java to run the game with instead of the one Mojang ships for this version.
    #[serde(default)]
    pub java_path: Option<PathBuf>,
    /// Group the instance is filed under on the home screen.
    #[serde(default)]
    pub group: Option<String>,
    /// The catalog modpack the instance was made from.
    #[serde(default)]
    pub pack: Option<PackOrigin>,
}

impl Instance {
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
    /// Add-ons the pack put in, so an update removes the ones it dropped and nothing the
    /// player added.
    #[serde(default)]
    pub addons: Vec<String>,
    /// The version being put in, while that is under way. Set, the launcher was closed before
    /// it finished, and the next start carries on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installing: Option<String>,
}

type Writers = Mutex<HashMap<String, Weak<Mutex<()>>>>;

/// Instances live in `root/<id>/`, each with its config and a `minecraft` game folder.
#[derive(Debug, Clone)]
pub struct Instances {
    root: PathBuf,
    writers: Arc<Writers>,
}

impl Instances {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            writers: Arc::default(),
        }
    }

    async fn writer(&self, id: &str) -> Result<OwnedMutexGuard<()>> {
        let id = checked_id(id)?;
        #[cfg(windows)]
        let id = &id.to_lowercase()[..];
        let lock = {
            let mut writers = self.writers.lock().await;
            writers.retain(|_, writer| writer.strong_count() > 0);
            if let Some(writer) = writers.get(id).and_then(Weak::upgrade) {
                writer
            } else {
                let writer = Arc::new(Mutex::new(()));
                writers.insert(id.to_owned(), Arc::downgrade(&writer));
                writer
            }
        };
        Ok(lock.lock_owned().await)
    }

    pub fn game_dir(&self, id: &str) -> PathBuf {
        self.root.join(id).join(GAME_DIR)
    }

    /// Where Java keeps the classes the instance's game loaded, outside the game folder so
    /// copies and exported packs leave it behind.
    pub fn class_archive(&self, id: &str) -> PathBuf {
        self.root.join(id).join(CLASS_ARCHIVE_FILE)
    }

    /// Whether `id` names an existing instance. Ids come from the UI, so anything that is not a
    /// plain folder name is refused before it reaches a path.
    pub fn exists(&self, id: &str) -> bool {
        is_valid_id(id) && self.root.join(id).join(CONFIG_FILE).is_file()
    }

    /// Every readable instance, most recently played first. Broken configs are skipped.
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

    /// Resolve an id supplied by the UI before reading or writing its files.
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
        let id = self.free_id(name).await?;
        let instance = Instance {
            id,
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
            pack,
        };
        let game_dir = self.game_dir(&instance.id);
        fs::create_dir_all(&game_dir)
            .await
            .map_err(|err| Error::io(&game_dir, err))?;
        self.save_new(&instance).await?;
        Ok(instance)
    }

    async fn save_new(&self, instance: &Instance) -> Result<()> {
        let path = self.root.join(checked_id(&instance.id)?).join(CONFIG_FILE);
        crate::fs::write_atomic(&path, &serde_json::to_vec_pretty(instance)?).await
    }

    /// Read the latest settings under the same lock as the write. A snapshot from
    /// before a download or a game session may be many edits out of date.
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

    pub(crate) async fn edit_if_changed(
        &self,
        id: &str,
        change: impl FnOnce(&mut Instance) -> Result<bool>,
    ) -> Result<Instance> {
        let writer = self.writer(id).await?;
        let mut current = self.require(id).await?;
        if !change(&mut current)? {
            return Ok(current);
        }
        let path = self.root.join(id).join(CONFIG_FILE);
        tokio::task::spawn_blocking(move || {
            // A cancelled command must not release the next writer halfway through a rename.
            let _writer = writer;
            crate::fs::write_atomic_blocking(&path, &serde_json::to_vec_pretty(&current)?)?;
            Ok(current)
        })
        .await
        .map_err(|err| Error::io(self.root.join(id), std::io::Error::other(err)))?
    }

    pub async fn set_memory(
        &self,
        id: &str,
        amount: Option<u32>,
        total_mb: u64,
    ) -> Result<Instance> {
        let max = crate::memory::max_mb(total_mb);
        let min = u32::try_from(crate::memory::MIN_MB).unwrap_or(max);
        self.edit(id, |instance| {
            instance.max_memory_mb = amount.map(|mb| mb.clamp(min.min(max), max));
            Ok(())
        })
        .await
    }

    pub async fn update_card(
        &self,
        id: &str,
        name: &str,
        icon: Option<String>,
        cover: Option<String>,
        group: Option<String>,
    ) -> Result<Instance> {
        self.edit(id, |instance| {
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
        auto_java_args: bool,
        java_args: &str,
        java_path: Option<PathBuf>,
    ) -> Result<Instance> {
        if !auto_java_args {
            crate::launch::manual_args(java_args)?;
        }
        self.edit(id, |instance| {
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
    pub async fn duplicate(&self, id: &str, name: &str) -> Result<Instance> {
        let source = self.root.join(checked_id(id)?);
        let mut instance = read_config(&source).await.ok_or_else(|| {
            Error::io(&source, std::io::Error::from(std::io::ErrorKind::NotFound))
        })?;
        instance.id = self.free_id(name).await?;
        name.trim().clone_into(&mut instance.name);
        instance.created_at = Timestamp::now();
        instance.last_played = None;
        instance.play_seconds = 0;
        instance.game_launches.clear();

        let target = self.root.join(&instance.id);
        let from = source.join(GAME_DIR);
        let to = target.join(GAME_DIR);
        let copied = tokio::task::spawn_blocking(move || copy_dir(&from, &to))
            .await
            .map_err(|err| Error::io(&target, std::io::Error::other(err)))?;
        if let Err(err) = async {
            copied?;
            self.save_new(&instance).await
        }
        .await
        {
            let _ = fs::remove_dir_all(&target).await;
            return Err(err);
        }
        Ok(instance)
    }

    /// Deleting an instance that is already gone is not an error: a cancelled import may
    /// have cleaned it up first.
    pub async fn delete(&self, id: &str) -> Result<()> {
        let _writer = self.writer(id).await?;
        let path = self.root.join(id);
        match fs::remove_dir_all(&path).await {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(Error::io(&path, err)),
        }
    }

    /// Creates an empty folder for `name` and returns its id. Creating the folder is what
    /// claims the id, so two instances made at once never share one.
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

/// Instance ids are folder names made by [`slug`], so a valid one is a single plain component.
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

/// The folder name is the id, so a folder copied by hand is a separate instance.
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
        let kind = entry.file_type().map_err(|err| Error::io(&path, err))?;
        if kind.is_dir() {
            copy_dir(&path, &target)?;
        } else if kind.is_file() && entry.file_name() != "session.lock" {
            std::fs::copy(&path, &target).map_err(|err| Error::io(&path, err))?;
        }
    }
    Ok(())
}

/// A folder name that is safe on every file system.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "instance".to_owned()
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

        instances.delete(&second.id).await.unwrap();
        assert_eq!(instances.list().await.unwrap().len(), 1);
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
            .duplicate(&original.id, "Survival copy")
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
        assert!(instances.delete("..").await.is_err());
        assert!(dir.path().join("instances").is_dir());
    }

    #[tokio::test]
    async fn missing_root_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let instances = Instances::new(dir.path().join("none"));

        assert_eq!(instances.list().await.unwrap(), Vec::new());
    }
}
