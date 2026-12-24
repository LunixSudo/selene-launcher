//! ZIP limits, entry options and extraction into a private staging directory.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive};

use crate::{Error, Result};

pub(crate) const ARCHIVE_LIMIT: u64 = 64 * 1024 * 1024 * 1024;
pub(crate) const ENTRY_LIMIT: usize = 250_000;

pub(crate) fn file_options(path: &Path, size: u64) -> SimpleFileOptions {
    let extension = path.extension().unwrap_or_default();
    let options = SimpleFileOptions::default().large_file(size >= u64::from(u32::MAX));
    if ["zip", "jar", "mrpack", "png", "jpg", "jpeg", "webp", "ogg"]
        .iter()
        .any(|ext| extension.eq_ignore_ascii_case(ext))
    {
        return options.compression_method(CompressionMethod::Stored);
    }
    let options = options.compression_method(CompressionMethod::Deflated);
    if extension.eq_ignore_ascii_case("mca") || extension.eq_ignore_ascii_case("mcr") {
        // Region chunks are already compressed, but their padding still packs well.
        options.compression_level(Some(2))
    } else {
        options
    }
}

pub(crate) fn relative(name: &str) -> Option<&Path> {
    (name.len() <= 4096 && name.split('/').all(crate::fs::portable_name)).then(|| Path::new(name))
}

pub(crate) fn open(path: &Path) -> Result<ZipArchive<File>> {
    let file = File::open(path).map_err(|e| Error::io(path, e))?;
    let zip = ZipArchive::new(file).map_err(|_| Error::InvalidArchive)?;
    if zip.len() > ENTRY_LIMIT {
        return Err(Error::InvalidArchive);
    }
    Ok(zip)
}

/// The caller chooses which validated paths belong to this kind of archive.
pub(crate) fn unpack(
    zip: &mut ZipArchive<File>,
    stage: &Path,
    include: impl Fn(&str) -> Result<bool>,
) -> Result<()> {
    unpack_under(zip, stage, "", include)
}

pub(crate) fn unpack_under(
    zip: &mut ZipArchive<File>,
    stage: &Path,
    prefix: &str,
    include: impl Fn(&str) -> Result<bool>,
) -> Result<()> {
    let mut left = ARCHIVE_LIMIT;
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|_| Error::InvalidArchive)?;
        let mut name = entry.name().map_err(|_| Error::InvalidArchive)?;
        // Older Windows ZIP writers use backslashes. Validate every component
        // after normalizing so either separator has the same meaning on every OS.
        if name.contains('\\') {
            name = name.replace('\\', "/").into();
        }
        let clean = name.strip_suffix('/').unwrap_or(&name);
        let rel = relative(clean).ok_or(Error::InvalidArchive)?;
        let size = entry.size();
        if entry.is_symlink()
            || size > left
            || entry
                .unix_mode()
                .is_some_and(|mode| !matches!(mode & 0o170_000, 0 | 0o040_000 | 0o100_000))
        {
            return Err(Error::InvalidArchive);
        }
        let (rel, name_in_project) = if prefix.is_empty() {
            (rel, clean)
        } else {
            let Some(name) = clean.strip_prefix(prefix) else {
                continue;
            };
            (relative(name).ok_or(Error::InvalidArchive)?, name)
        };
        if !include(name_in_project)? {
            continue;
        }
        let dest = stage.join(rel);
        if entry.is_dir() || name.ends_with('/') {
            if size != 0 {
                return Err(Error::InvalidArchive);
            }
            fs::create_dir_all(&dest).map_err(|e| Error::io(&dest, e))?;
            continue;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let mut out = File::create_new(&dest).map_err(|e| Error::io(&dest, e))?;
        let actual =
            io::copy(&mut entry.take(size + 1), &mut out).map_err(|err| match err.kind() {
                io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => Error::InvalidArchive,
                _ => Error::io(&dest, err),
            })?;
        if actual != size {
            return Err(Error::InvalidArchive);
        }
        left -= actual;
    }
    Ok(())
}
