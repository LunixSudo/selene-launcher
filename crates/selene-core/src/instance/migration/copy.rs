use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;

use super::Source;
use super::scan::local_dir;
use crate::fs::{check_unlinked, is_link, portable_name};
use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyProgress {
    pub bytes_copied: u64,
    pub total_bytes: u64,
    pub verifying: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Inventory {
    pub bytes: u64,
    pub worlds: usize,
    pub mods: usize,
    pub removable: bool,
}

const MAX_ENTRIES: usize = 500_000;
const MAX_DEPTH: usize = 80;
const REPORT_EVERY: Duration = Duration::from_millis(100);

struct Entry {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
    directory: bool,
}

impl Entry {
    fn check(&self, meta: &Metadata) -> Result<()> {
        self.check_at(meta, self.modified)
    }

    fn check_at(&self, meta: &Metadata, modified: Option<SystemTime>) -> Result<()> {
        if is_link(meta)
            || self.directory != meta.is_dir()
            || (!self.directory && (!meta.is_file() || meta.len() != self.size))
            || modified != meta.modified().ok()
        {
            return Err(Error::ContentChanged);
        }
        Ok(())
    }
}

fn file_error(error: io::Error) -> Error {
    Error::io("Minecraft", error)
}

pub(super) fn transfer(
    source: &Source,
    game: &Path,
    available_bytes: Option<u64>,
    mut report: impl FnMut(CopyProgress),
) -> Result<()> {
    let destination = game.canonicalize().map_err(file_error)?;
    let plan = Plan::build(source, Some(&destination), None)?;
    if available_bytes.is_some_and(|free| plan.inventory.bytes > free) {
        return Err(file_error(io::ErrorKind::StorageFull.into()));
    }

    let mut progress = CopyProgress {
        total_bytes: plan.inventory.bytes,
        ..CopyProgress::default()
    };
    report(progress);
    let mut last = Instant::now();
    let mut buffer = vec![0_u8; 256 * 1024];
    for entry in &plan.entries {
        let path = source.path(&entry.path)?;
        entry.check(&path.symlink_metadata().map_err(file_error)?)?;
        unlinked(game, &entry.path)?;
        let dest = game.join(&entry.path);
        if entry.directory {
            fs::create_dir(&dest).map_err(file_error)?;
            continue;
        }
        let mut input = open_file(&path)?;
        entry.check(&input.metadata().map_err(file_error)?)?;
        let mut output = File::create_new(&dest).map_err(file_error)?;
        let mut remaining = entry.size;
        while remaining != 0 {
            let count = (&mut input)
                .take(remaining)
                .read(&mut buffer)
                .map_err(file_error)?;
            if count == 0 {
                return Err(Error::ContentChanged);
            }
            output.write_all(&buffer[..count]).map_err(file_error)?;
            remaining -= count as u64;
            progress.bytes_copied += count as u64;
            if last.elapsed() >= REPORT_EVERY {
                report(progress);
                last = Instant::now();
            }
        }
        if let Some(modified) = entry.modified {
            output.set_modified(modified).map_err(file_error)?;
        }
    }

    report(progress);
    plan.verify(source, game, &mut report)
}

fn unlinked(root: &Path, relative: &Path) -> Result<()> {
    check_unlinked(root, relative).map_err(|_| Error::ContentChanged)
}

impl Source {
    fn path(&self, relative: &Path) -> Result<PathBuf> {
        if let Some(mods) = &self.mods
            && let Ok(rest) = relative.strip_prefix("mods")
        {
            if rest.as_os_str().is_empty() {
                return Ok(mods.clone());
            }
            unlinked(mods, rest)?;
            return Ok(mods.join(rest));
        }
        unlinked(&self.game, relative)?;
        Ok(self.game.join(relative))
    }
}

fn open_file(path: &Path) -> Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).map_err(file_error)?;
    let meta = file.metadata().map_err(file_error)?;
    if !meta.is_file() || is_link(&meta) {
        return Err(Error::ContentChanged);
    }
    Ok(file)
}

fn lock_world(path: &Path) -> Result<File> {
    let file = open_file(path).map_err(|_| Error::SaveChanged)?;
    file.try_lock_shared().map_err(|_| Error::SaveChanged)?;
    #[cfg(target_os = "linux")]
    {
        use nix::fcntl::{FcntlArg, fcntl};
        use nix::libc;

        // Java's record locks are independent of flock on Linux. An OFD lock
        // stays with this file even if another reader closes the same path.
        let lock = libc::flock {
            l_type: libc::F_RDLCK.try_into().map_err(|_| Error::SaveChanged)?,
            l_whence: libc::SEEK_SET.try_into().map_err(|_| Error::SaveChanged)?,
            l_start: 0,
            l_len: 0,
            l_pid: 0,
        };
        fcntl(&file, FcntlArg::F_OFD_SETLK(&lock)).map_err(|_| Error::SaveChanged)?;
    }
    Ok(file)
}

pub(super) fn inventory(source: &Source, stop: &dyn Fn() -> bool) -> Option<Inventory> {
    let plan = Plan::build(source, None, Some(stop)).ok()?;
    Some(Inventory {
        removable: !plan.unmigrated && plan.inventory.bytes > 0,
        ..plan.inventory
    })
}

#[derive(Default)]
struct Plan<'a> {
    entries: Vec<Entry>,
    inventory: Inventory,
    visited: usize,
    preview: Option<&'a dyn Fn() -> bool>,
    locks: Vec<File>,
    unmigrated: bool,
    roots: Vec<(PathBuf, Option<SystemTime>)>,
}

impl<'a> Plan<'a> {
    fn build(
        source: &Source,
        destination: Option<&Path>,
        preview: Option<&'a dyn Fn() -> bool>,
    ) -> Result<Self> {
        let mut plan = Self {
            preview,
            ..Self::default()
        };
        for dir in std::iter::once(&source.game).chain(&source.mods) {
            if !local_dir(dir) {
                return Err(Error::ContentChanged);
            }
            if let Some(destination) = destination {
                let root = dir.canonicalize().map_err(file_error)?;
                if destination.starts_with(&root) || root.starts_with(destination) {
                    return Err(Error::ContentChanged);
                }
                plan.roots.push((
                    dir.clone(),
                    dir.metadata().map_err(file_error)?.modified().ok(),
                ));
            }
        }
        plan.visit(source, &source.game, Path::new(""), 0)?;
        if let Some(mods) = &source.mods {
            let meta = mods.symlink_metadata().map_err(file_error)?;
            plan.include(source, mods, Path::new("mods"), 1, &meta)?;
        }
        Ok(plan)
    }

    fn visit(&mut self, source: &Source, dir: &Path, relative: &Path, depth: usize) -> Result<()> {
        let parent = relative
            .iter()
            .next()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let saves = parent.eq_ignore_ascii_case("saves");
        let mods = parent.eq_ignore_ascii_case("mods");
        for entry in fs::read_dir(dir).map_err(file_error)? {
            self.visited += 1;
            if self.visited > MAX_ENTRIES || self.preview.is_some_and(|stop| stop()) {
                return Err(Error::InvalidPack("game directory is too large".into()));
            }
            let entry = entry.map_err(file_error)?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .filter(|v| portable_name(v))
                .ok_or(Error::ContentChanged)?;
            let lower = name.to_ascii_lowercase();
            let private = excluded(&lower)
                && !(saves
                    && depth == 1
                    && !lower.starts_with('.')
                    && entry.file_type().is_ok_and(|kind| kind.is_dir())
                    && super::scan::local_file(&entry.path().join("level.dat")));
            if private || (depth == 0 && !source.wants(&lower, &entry)) {
                self.unmigrated |= depth != 0 || !disposable(&lower);
                continue;
            }
            // Directory enumeration can return a stale modification time on Windows.
            let meta = if self.preview.is_some() {
                entry.metadata()
            } else {
                entry.path().symlink_metadata()
            }
            .map_err(file_error)?;
            if meta.is_file() {
                if saves && depth == 2 && lower == "session.lock" {
                    if self.preview.is_none() {
                        self.locks.push(lock_world(&entry.path())?);
                    }
                    continue;
                }
                if saves && depth == 2 && lower == "level.dat" {
                    self.inventory.worlds += 1;
                }
                if mods && is_mod(&lower) {
                    self.inventory.mods += 1;
                }
            }
            self.include(
                source,
                &entry.path(),
                &relative.join(name),
                depth + 1,
                &meta,
            )?;
        }
        Ok(())
    }

    fn include(
        &mut self,
        source: &Source,
        path: &Path,
        relative: &Path,
        depth: usize,
        meta: &Metadata,
    ) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(Error::InvalidPack(
                "game directory is too large or deeply nested".into(),
            ));
        }
        if is_link(meta) || !(meta.is_dir() || meta.is_file()) {
            return Err(Error::ContentChanged);
        }
        let size = if meta.is_file() { meta.len() } else { 0 };
        self.inventory.bytes = self
            .inventory
            .bytes
            .checked_add(size)
            .ok_or_else(|| file_error(io::ErrorKind::StorageFull.into()))?;
        if self.preview.is_none() {
            self.entries.push(Entry {
                path: relative.to_owned(),
                size,
                modified: meta.modified().ok(),
                directory: meta.is_dir(),
            });
        }
        if meta.is_dir() {
            self.visit(source, path, relative, depth)?;
        }
        Ok(())
    }
}

impl Plan<'_> {
    fn verify(
        &self,
        source: &Source,
        game: &Path,
        report: &mut impl FnMut(CopyProgress),
    ) -> Result<()> {
        let mut progress = CopyProgress {
            total_bytes: self.inventory.bytes,
            bytes_copied: 0,
            verifying: true,
        };
        report(progress);
        let mut previous = Instant::now();
        let mut left = vec![0_u8; 256 * 1024];
        let mut right = vec![0_u8; left.len()];
        let mut verified = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let original = source.path(&entry.path)?;
            unlinked(game, &entry.path)?;
            let destination = game.join(&entry.path);
            if entry.directory {
                let meta = destination.symlink_metadata().map_err(file_error)?;
                if !meta.is_dir() || is_link(&meta) {
                    return Err(Error::ContentChanged);
                }
                verified.push(meta.modified().ok());
                continue;
            }
            let mut input = open_file(&original)?;
            let mut output = open_file(&destination)?;
            entry.check(&input.metadata().map_err(file_error)?)?;
            let meta = output.metadata().map_err(file_error)?;
            if meta.len() != entry.size {
                return Err(Error::ContentChanged);
            }
            verified.push(meta.modified().ok());
            let mut remaining = entry.size;
            while remaining != 0 {
                let count = usize::try_from(remaining)
                    .unwrap_or(usize::MAX)
                    .min(left.len());
                input.read_exact(&mut left[..count]).map_err(file_error)?;
                output.read_exact(&mut right[..count]).map_err(file_error)?;
                if left[..count] != right[..count] {
                    return Err(Error::ContentChanged);
                }
                remaining -= count as u64;
                progress.bytes_copied += count as u64;
                if previous.elapsed() >= REPORT_EVERY {
                    report(progress);
                    previous = Instant::now();
                }
            }
        }
        report(progress);
        for (root, modified) in &self.roots {
            if !local_dir(root) || root.metadata().map_err(file_error)?.modified().ok() != *modified
            {
                return Err(Error::ContentChanged);
            }
        }
        for (entry, modified) in self.entries.iter().zip(verified) {
            let path = source.path(&entry.path)?;
            entry.check(&path.symlink_metadata().map_err(file_error)?)?;
            unlinked(game, &entry.path)?;
            let destination = game.join(&entry.path);
            entry.check_at(
                &destination.symlink_metadata().map_err(file_error)?,
                modified,
            )?;
        }
        Ok(())
    }
}

pub(super) fn verified_recycle(
    source: &Source,
    game: &Path,
    mut report: impl FnMut(CopyProgress),
    recycle: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if !local_dir(game) {
        return Err(Error::ContentChanged);
    }
    let destination = game.canonicalize().map_err(file_error)?;
    let plan = Plan::build(source, Some(&destination), None)?;
    if plan.unmigrated || plan.inventory.bytes == 0 {
        return Err(Error::ContentChanged);
    }
    plan.verify(source, game, &mut report)?;
    recycle()
}

fn disposable(name: &str) -> bool {
    matches!(
        name,
        "logs"
            | "crash-reports"
            | "cache"
            | "caches"
            | "server-resource-packs"
            | "minecraftinstance.json"
            | "instance.json"
            | "desktop.ini"
            | "thumbs.db"
            | ".fabric"
            | ".quilt"
            | "usercache.json"
            | "natives"
            | "manifest.json"
    )
}

fn is_mod(name: &str) -> bool {
    let base = name.strip_suffix(".disabled").unwrap_or(name);
    matches!(base.rsplit_once('.'), Some((_, "jar" | "zip" | "litemod")))
}

fn excluded(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".ssh"
            | ".secrets"
            | ".env"
            | "accounts"
            | "accounts.json"
            | "launcher_accounts.json"
            | "launcher_accounts_microsoft_store.json"
            | "launcher_profiles.json"
            | "launcher_profiles_microsoft_store.json"
            | "usercache.json"
            | "authlib-injector.json"
            | "credentials.json"
            | "usernamecache.json"
            | "account.json"
            | "account_data.json"
            | "access_tokens.json"
            | "auth_tokens.json"
            | "token.json"
            | "passwords.txt"
            | "passwords.json"
            | "tokens.json"
            | "secrets.bin"
            | "auth.json"
            | "accounts.dat"
            | "tlauncherprofiles.json"
            | "launcher_settings.json"
            | "launcher_msa_credentials.bin"
            | "launcher_msa_credentials_microsoft_store.bin"
            | "access_token"
            | "refresh_token"
            | "desktop.ini"
            | "thumbs.db"
    ) || name.starts_with(".env.")
        || matches!(
            name.rsplit_once('.'),
            Some((_, "pem" | "key" | "pfx" | "p12"))
        )
}

impl Source {
    fn wants(&self, name: &str, entry: &fs::DirEntry) -> bool {
        if name == "mods" {
            return self.mods.is_none();
        }
        if name.starts_with(['.', '#']) || name.starts_with("launcher_") || root_metadata(name) {
            return false;
        }
        game_file(name)
            || (self.dedicated
                && (entry.file_type().is_ok_and(|t| t.is_dir()) || extra_config(name)))
    }
}

fn root_metadata(name: &str) -> bool {
    matches!(
        name,
        "instance.json"
            | "minecraftinstance.json"
            | "mmc-pack.json"
            | "profile.json"
            | "manifest.json"
            | "modrinth.index.json"
            | "config.json"
            | "assets"
            | "bin"
            | "cache"
            | "caches"
            | "crash-reports"
            | "debug"
            | "downloads"
            | "installer"
            | "java"
            | "libraries"
            | "logs"
            | "natives"
            | "runtime"
            | "runtimes"
            | "server-resource-packs"
            | "versions"
            | "webcache"
            | "launcher"
            | "auth"
            | "profiles"
            | "instances"
    )
}

fn extra_config(name: &str) -> bool {
    matches!(
        name.rsplit_once('.'),
        Some((
            _,
            "toml"
                | "cfg"
                | "ini"
                | "properties"
                | "json"
                | "json5"
                | "txt"
                | "yml"
                | "yaml"
                | "nbt"
                | "dat"
        ))
    )
}

// A custom gameDir may be a general-purpose folder. Only recognize game data here.
fn game_file(name: &str) -> bool {
    matches!(
        name,
        "saves"
            | "screenshots"
            | "resourcepacks"
            | "shaderpacks"
            | "texturepacks"
            | "datapacks"
            | "config"
            | "defaultconfigs"
            | "serverconfig"
            | "kubejs"
            | "scripts"
            | "global_packs"
            | "globalpacks"
            | "global_resource_packs"
            | "global_data_packs"
            | "openloader"
            | "patchouli_books"
            | "resources"
            | "plugins"
            | "schematics"
            | "distant_horizons"
            | "distanthorizons"
            | "figura"
            | "emotes"
            | "ftbquests"
            | "automodpack"
            | "customnpcs"
            | "wdl"
            | "worldmap"
            | "blueprints"
            | "litematica"
            | "xaero"
            | "xaerominimap"
            | "xaeroworldmap"
            | "xaerowaypoints"
            | "journeymap"
            | "voxelmap"
            | "replay_recordings"
            | "backups"
            | "worldedit"
            | "packmenu"
            | "custommainmenu"
            | "options.txt"
            | "optionsof.txt"
            | "optionsshaders.txt"
            | "optionsviveprofiles.txt"
            | "servers.dat"
            | "servers.dat_old"
            | "hotbar.nbt"
            | "realms_persistence.json"
            | "icon.png"
    )
}
