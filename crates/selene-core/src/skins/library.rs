use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{MAX_SKIN_BYTES, SavedSkin, Variant, check_skin};
use crate::download::sha1_bytes;
use crate::fs::{is_link, read_limited, stage_file, write_atomic_blocking};
use crate::{Error, Result};

const MAX_INDEX_BYTES: usize = 8 * 1024 * 1024;

pub struct SkinLibrary {
    dir: PathBuf,
    writer: Mutex<()>,
}

impl SkinLibrary {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            writer: Mutex::new(()),
        }
    }

    pub fn busy(&self) -> bool {
        matches!(
            self.writer.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        )
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn list(&self) -> Result<Vec<SavedSkin>> {
        let _guard = self.lock();
        self.index()
    }

    fn index(&self) -> Result<Vec<SavedSkin>> {
        self.check_dir()?;
        let Some(bytes) = read_file(&self.index_path(), MAX_INDEX_BYTES)? else {
            return Ok(Vec::new());
        };
        let skins: Vec<SavedSkin> = serde_json::from_slice(&bytes)?;
        let mut unique = HashSet::with_capacity(skins.len());
        for skin in &skins {
            if !valid_id(&skin.id) || !unique.insert(&skin.id) {
                return Err(Error::InvalidSkin);
            }
        }
        Ok(skins)
    }

    pub fn file(&self, id: &str) -> Result<PathBuf> {
        if !valid_id(id) {
            return Err(Error::InvalidSkin);
        }
        Ok(self.dir.join(format!("{id}.png")))
    }

    pub fn read(&self, id: &str) -> Result<Vec<u8>> {
        self.check_dir()?;
        let png = read_file(&self.file(id)?, MAX_SKIN_BYTES)?.ok_or(Error::InvalidSkin)?;
        if sha1_bytes(&png) != id {
            return Err(Error::InvalidSkin);
        }
        check_skin(&png)?;
        Ok(png)
    }

    pub fn for_upload(&self, id: &str) -> Result<(Variant, Vec<u8>)> {
        let _guard = self.lock();
        let skin = self
            .index()?
            .into_iter()
            .find(|skin| skin.id == id)
            .ok_or(Error::InvalidSkin)?;
        Ok((skin.variant, self.read(id)?))
    }

    pub fn import(&self, path: &Path, variant: Variant) -> Result<SavedSkin> {
        let png = read_file(path, MAX_SKIN_BYTES)?.ok_or(Error::InvalidSkin)?;
        let name = path
            .file_stem()
            .ok_or(Error::InvalidSkin)?
            .to_string_lossy();
        self.add(&png, &name, variant)
    }

    pub fn add(&self, png: &[u8], name: &str, variant: Variant) -> Result<SavedSkin> {
        check_skin(png)?;
        let skin = SavedSkin {
            id: sha1_bytes(png),
            name: name.to_owned(),
            variant,
        };
        let _guard = self.lock();
        let mut skins = self.index()?;
        skins.retain(|saved| saved.id != skin.id);
        skins.insert(0, skin.clone());
        let path = self.file(&skin.id)?;
        if let Some(existing) = read_file(&path, MAX_SKIN_BYTES)? {
            if existing != png {
                return Err(Error::InvalidSkin);
            }
            self.save(&skins)?;
        } else {
            std::fs::create_dir_all(&self.dir).map_err(|err| Error::io(&self.dir, err))?;
            install(&path, png).map_err(|err| Error::io(&path, err))?;
            if let Err(err) = self.save(&skins) {
                let _ = std::fs::remove_file(&path);
                return Err(err);
            }
        }
        Ok(skin)
    }

    pub fn set_variant(&self, id: &str, variant: Variant) -> Result<()> {
        let _guard = self.lock();
        let mut skins = self.index()?;
        let skin = skins
            .iter_mut()
            .find(|skin| skin.id == id)
            .ok_or(Error::InvalidSkin)?;
        self.read(id)?;
        if skin.variant == variant {
            return Ok(());
        }
        skin.variant = variant;
        self.save(&skins)
    }

    pub fn forget(&self, id: &str) -> Result<()> {
        let _guard = self.lock();
        let mut skins = self.index()?;
        skins.retain(|skin| skin.id != id);
        self.save(&skins)
    }

    pub fn recycle(&self, id: &str, recycle: impl FnOnce(&Path) -> io::Result<()>) -> Result<()> {
        let _guard = self.lock();
        let mut skins = self.index()?;
        let index = skins
            .iter()
            .position(|skin| skin.id == id)
            .ok_or(Error::InvalidSkin)?;
        let path = self.file(id)?;
        let owned = match read_file(&path, MAX_SKIN_BYTES) {
            Ok(Some(png)) => sha1_bytes(&png) == id,
            Ok(None) | Err(Error::InvalidSkin) => false,
            Err(error) => return Err(error),
        };
        let removed = skins.remove(index);
        self.save(&skins)?;
        if owned && let Err(error) = recycle(&path) {
            skins.insert(index, removed);
            self.save(&skins)?;
            return Err(Error::io(path, error));
        }
        Ok(())
    }

    fn save(&self, skins: &[SavedSkin]) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(skins)?;
        if bytes.len() > MAX_INDEX_BYTES {
            return Err(Error::InvalidSkin);
        }
        write_atomic_blocking(&self.index_path(), &bytes)
    }

    pub(super) fn index_path(&self) -> PathBuf {
        self.dir.join("skins.json")
    }

    fn check_dir(&self) -> Result<()> {
        match std::fs::symlink_metadata(&self.dir) {
            Ok(meta) if meta.is_dir() && !is_link(&meta) => Ok(()),
            Ok(_) => Err(Error::InvalidSkin),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(Error::io(&self.dir, err)),
        }
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 40
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn read_file(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(Error::io(path, err)),
    };
    if is_link(&meta) || !meta.is_file() || meta.len() > limit as u64 {
        return Err(Error::InvalidSkin);
    }
    let file = std::fs::File::open(path).map_err(|err| Error::io(path, err))?;
    read_limited(file, limit as u64)
        .map(Some)
        .map_err(|err| Error::io(path, err))
}

fn install(path: &Path, png: &[u8]) -> io::Result<()> {
    let mut temporary = stage_file(path, ".tmp")?;
    temporary.write_all(png)?;
    temporary.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}
