use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use tempfile::TempPath;
use tokio::sync::oneshot;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::{OVERRIDES, safe_relative_path, zip_path};
use crate::archive::{ARCHIVE_LIMIT, ENTRY_LIMIT, file_options};
use crate::{Error, Result, fs};

const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;

pub(crate) fn open(pack: &Path) -> Result<ZipArchive<File>> {
    let file = File::open(pack).map_err(|err| Error::io(pack, err))?;
    let archive =
        ZipArchive::new(file).map_err(|_| Error::InvalidPack("not a zip archive".into()))?;
    if archive.len() > ENTRY_LIMIT {
        return Err(Error::InvalidPack("too many entries in archive".into()));
    }
    Ok(archive)
}

pub(crate) fn read_pack_json<T: serde::de::DeserializeOwned>(
    archive: &mut ZipArchive<File>,
    name: &str,
) -> Result<T> {
    let entry = archive
        .by_name(name)
        .map_err(|_| Error::InvalidPack(format!("{name} is missing")))?;
    if entry.size() > MAX_INDEX_BYTES {
        return Err(Error::InvalidPack(format!("{name} is too large")));
    }
    let bytes =
        crate::fs::read_limited(entry, MAX_INDEX_BYTES).map_err(|err| Error::io(name, err))?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub(crate) async fn write_pack(
    out: &Path,
    index_name: &'static str,
    index: Vec<u8>,
    game_dir: &Path,
    copied: Vec<PathBuf>,
    folders: &[String],
) -> Result<()> {
    let path = out.to_owned();
    let game_dir = game_dir.to_owned();
    let folders = folders.to_vec();
    let (cancel, _listening) = oneshot::channel();
    let temporary = tokio::task::spawn_blocking(move || {
        let entries = collect_files(&game_dir, copied, &folders)?;
        stage(&path, index_name, &index, &game_dir, entries, &cancel)
    })
    .await
    .map_err(|err| Error::io(out, io::Error::other(err)))??;
    fs::replace_staged(temporary, out).await
}

fn collect_files(root: &Path, mut files: Vec<PathBuf>, folders: &[String]) -> Result<Vec<PathBuf>> {
    let mut pending = Vec::new();
    for folder in folders {
        let path = safe_relative_path(folder)?;
        fs::check_unlinked(root, &path)?;
        pending.push(path);
    }
    while let Some(folder) = pending.pop() {
        let dir = root.join(&folder);
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(Error::io(dir, err)),
        };
        for entry in entries {
            let entry = entry.map_err(|err| Error::io(&dir, err))?;
            let relative = folder.join(entry.file_name());
            let meta = entry
                .metadata()
                .map_err(|err| Error::io(entry.path(), err))?;
            if fs::is_link(&meta) {
                continue;
            }
            if meta.is_dir() {
                pending.push(relative);
            } else if meta.is_file() {
                files.push(relative);
            }
        }
    }
    files.sort_unstable();
    files.dedup();
    Ok(files)
}

fn stage(
    out: &Path,
    index_name: &str,
    index: &[u8],
    game_dir: &Path,
    entries: Vec<PathBuf>,
    cancel: &oneshot::Sender<()>,
) -> Result<TempPath> {
    if entries.len() >= ENTRY_LIMIT || index.len() as u64 > MAX_INDEX_BYTES {
        return Err(Error::InvalidPack("pack exceeds the supported size".into()));
    }
    let previous = out.canonicalize().ok();
    let mut temp = fs::stage_file(out, ".tmp").map_err(|err| Error::io(out, err))?;
    let mut zip = ZipWriter::new(temp.as_file_mut());
    let zip_err = |err: zip::result::ZipError| Error::io(out, err.into());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(index_name, options).map_err(zip_err)?;
    zip.write_all(index).map_err(|err| Error::io(out, err))?;

    let mut remaining = ARCHIVE_LIMIT;
    let mut buffer = vec![0; 64 * 1024];
    for relative in entries {
        fs::check_unlinked(game_dir, &relative)?;
        let source = game_dir.join(&relative);
        if let Some(previous) = &previous
            && source.canonicalize().is_ok_and(|path| &path == previous)
        {
            continue;
        }
        let name = zip_path(&relative);
        safe_relative_path(&name)?;
        let input = File::open(&source).map_err(|err| Error::io(&source, err))?;
        let size = input
            .metadata()
            .map_err(|err| Error::io(&source, err))?
            .len();
        remaining = remaining
            .checked_sub(size)
            .ok_or_else(|| Error::InvalidPack("overrides exceed the supported size".into()))?;
        let options = file_options(&relative, size);
        zip.start_file(format!("{OVERRIDES}/{name}"), options)
            .map_err(zip_err)?;
        copy_entry(input, &mut zip, size, &mut buffer, cancel)
            .map_err(|err| Error::io(&source, err))?;
    }
    zip.finish().map_err(zip_err)?;
    Ok(temp.into_temp_path())
}

pub(super) fn copy_entry(
    entry: impl Read,
    out: &mut impl Write,
    size: u64,
    buffer: &mut [u8],
    cancel: &oneshot::Sender<()>,
) -> io::Result<()> {
    let mut input = entry.take(size + 1);
    let mut written = 0;
    loop {
        if cancel.is_closed() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let count = input.read(buffer)?;
        if count == 0 {
            break;
        }
        out.write_all(&buffer[..count])?;
        written += count as u64;
    }
    if written != size {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "incorrect size in archive",
        ));
    }
    Ok(())
}
