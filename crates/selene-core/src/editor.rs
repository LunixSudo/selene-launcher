//! Validates text file reads and writes for the editor and game settings.
use std::fs::{self, File, Metadata};
use std::io::{self, Write};
use std::path::Path;

use serde::Serialize;

const LIMIT: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum EditError {
    #[error("invalid file path")]
    InvalidPath,
    #[error("expected a text file of at most 1 MiB")]
    FileTooLarge,
    #[error("the file changed before it could be saved")]
    EditConflict,
    #[error("the file is read-only")]
    ReadOnly,
    #[error("could not read or write the file")]
    Io,
}

impl From<io::Error> for EditError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::PermissionDenied => Self::ReadOnly,
            io::ErrorKind::InvalidData => Self::FileTooLarge,
            _ => Self::Io,
        }
    }
}

/// The Explorer command only accepts regular local paths. Reject device names and alternate data
/// streams.
pub fn check_local_path(path: &Path) -> Result<(), EditError> {
    use std::path::Component;

    if !path.is_absolute() || path.file_name().is_none() {
        return Err(EditError::InvalidPath);
    }
    let mut current = std::path::PathBuf::new();
    for part in path.components() {
        current.push(part);
        match part {
            Component::RootDir => continue,
            #[cfg(windows)]
            Component::Prefix(prefix) if matches!(prefix.kind(), std::path::Prefix::Disk(_)) => {
                continue;
            }
            Component::Normal(name) if name.to_str().is_some_and(crate::fs::portable_name) => {}
            _ => return Err(EditError::InvalidPath),
        }
        if crate::fs::is_link(&current.symlink_metadata()?) {
            return Err(EditError::InvalidPath);
        }
    }
    Ok(())
}

fn metadata(path: &Path) -> Result<Metadata, EditError> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || crate::fs::is_link(&meta) {
        return Err(EditError::InvalidPath);
    }
    if meta.len() > LIMIT {
        return Err(EditError::FileTooLarge);
    }
    Ok(meta)
}

fn check_text(bytes: &[u8]) -> Result<(), EditError> {
    if bytes.len() as u64 > LIMIT || bytes.contains(&0) {
        return Err(EditError::FileTooLarge);
    }
    Ok(())
}

pub fn read(path: &Path) -> Result<String, EditError> {
    String::from_utf8(read_bytes(path)?).map_err(|_| EditError::FileTooLarge)
}

pub(crate) fn read_bytes(path: &Path) -> Result<Vec<u8>, EditError> {
    metadata(path)?;
    let bytes = crate::fs::read_limited(File::open(path)?, LIMIT)?;
    check_text(&bytes)?;
    Ok(bytes)
}

/// A file opened from the shell must already exist.
pub fn save(path: &Path, text: &str, original: &str) -> Result<(), EditError> {
    write(path, text, Some(original))
}

pub(crate) fn write(path: &Path, text: &str, original: Option<&str>) -> Result<(), EditError> {
    write_bytes(path, text.as_bytes(), original.map(str::as_bytes))
}

pub(crate) fn write_bytes(
    path: &Path,
    bytes: &[u8],
    original: Option<&[u8]>,
) -> Result<(), EditError> {
    check_text(bytes)?;
    let parent = path.parent().ok_or(EditError::InvalidPath)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;

    let Some(original) = original else {
        return temp.persist_noclobber(path).map(|_| ()).map_err(|err| {
            if err.error.kind() == io::ErrorKind::AlreadyExists {
                EditError::EditConflict
            } else {
                err.error.into()
            }
        });
    };

    // Another editor may have saved or deleted this file while the window was open.
    if !path.try_exists()? {
        return Err(EditError::EditConflict);
    }
    let permissions = metadata(path)?.permissions();
    if permissions.readonly() {
        return Err(EditError::ReadOnly);
    }
    let file = File::options().read(true).write(true).open(path)?;
    file.try_lock().map_err(|_| EditError::EditConflict)?;
    if crate::fs::read_limited(&file, LIMIT)? != original {
        return Err(EditError::EditConflict);
    }
    fs::set_permissions(temp.path(), permissions)?;
    // On Windows, tempfile uses MoveFileEx, which can't replace the open destination here. With
    // std::fs::rename we can keep the lock until the replacement finishes.
    fs::rename(temp.path(), path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_bom_and_crlf_and_rejects_stale_saves() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Мой проект & пример.rs");
        let before = "\u{feff}fn main() {}\r\n";
        let after = "\u{feff}fn main() {\r\n}\r\n";
        fs::write(&path, before).unwrap();
        assert!(check_local_path(&path).is_ok());
        assert!(check_local_path(Path::new("relative.txt")).is_err());
        assert!(check_local_path(&path.with_file_name("data.txt:stream")).is_err());
        assert_eq!(read(&path).unwrap(), before);
        save(&path, after, before).unwrap();
        assert_eq!(save(&path, "other", before), Err(EditError::EditConflict));
        assert_eq!(read(&path).unwrap(), after);
        fs::remove_file(&path).unwrap();
        assert_eq!(save(&path, "other", after), Err(EditError::EditConflict));
        assert!(!path.exists());
        assert_eq!(temp.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn rejects_binary_oversized_and_invalid_utf8_input() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("data.txt");
        for contents in [vec![0, 1], vec![255], vec![b'a'; 1024 * 1024 + 1]] {
            fs::write(&path, &contents).unwrap();
            assert_eq!(read(&path), Err(EditError::FileTooLarge));
        }
        assert_eq!(read(temp.path()), Err(EditError::InvalidPath));
        assert_eq!(save(&path, "a\0b", ""), Err(EditError::FileTooLarge));
    }

    #[test]
    fn read_only_files_remain_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("locked.txt");
        fs::write(&path, "original").unwrap();
        let old = path.metadata().unwrap().permissions();
        let mut locked = old.clone();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked).unwrap();
        let result = save(&path, "replacement", "original");
        fs::set_permissions(&path, old).unwrap();
        assert_eq!(result, Err(EditError::ReadOnly));
        assert_eq!(read(&path).unwrap(), "original");
    }
}
