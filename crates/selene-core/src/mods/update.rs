//! Download into the destination volume first. Only the short filesystem commit
//! can move installed files, so cancelling a download leaves the instance intact.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use reqwest::Client;

use super::changes::{Changes, edit, regular_file, staging};
use super::{
    ContentKind, DISABLED_SUFFIX, DOWNLOAD_CONCURRENCY, ModFile, RemoteFile, base_name,
    lock_hashes, safe_file_name,
};
use crate::download::{self, Download, Progress};
use crate::{Error, Result};

struct Original {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
    sha1: String,
}

impl Original {
    fn new(dir: &Path, kind: ContentKind, file: &ModFile) -> Result<Self> {
        let name = safe_file_name(&file.file_name)?;
        if kind.state(Path::new(name)) != Some(file.enabled) {
            return Err(Error::ContentChanged);
        }
        Ok(Self {
            path: dir.join(name),
            size: file.size,
            modified: file.modified,
            sha1: file.sha1.clone(),
        })
    }

    fn verify(&self, buffer: &mut Vec<u8>) -> Result<()> {
        let meta = regular_file(&self.path)?.ok_or(Error::ContentChanged)?;
        if meta.len() != self.size
            || meta.modified().ok() != self.modified
            || !download::hash_file(&self.path, buffer)?.eq_ignore_ascii_case(&self.sha1)
        {
            return Err(Error::ContentChanged);
        }
        Ok(())
    }
}

fn check_target(root: &Path, file: &Path) -> Result<()> {
    let relative = file.strip_prefix(root).map_err(|_| Error::ContentChanged)?;
    crate::fs::check_unlinked(root, relative)?;
    let mut off = file.as_os_str().to_owned();
    off.push(DISABLED_SUFFIX);
    if regular_file(Path::new(&off))?.is_some() {
        return Err(Error::ContentChanged);
    }
    Ok(())
}

fn prepare_new(root: &Path, files: Vec<Download>) -> Result<(Changes, Vec<Download>)> {
    let mut required = BTreeMap::new();
    let mut order = Vec::with_capacity(files.len());
    let mut buffer = Vec::new();
    for file in files {
        check_target(root, &file.path)?;
        if regular_file(&file.path)?.is_some() {
            if file.sha1.is_empty()
                || !download::hash_file(&file.path, &mut buffer)?.eq_ignore_ascii_case(&file.sha1)
            {
                return Err(Error::ContentChanged);
            }
            continue;
        }
        // The map checks for collisions. Do not let alphabetical file names
        // decide the commit order of dependencies and requested projects.
        if !required.contains_key(&file.path) {
            order.push(file.path.clone());
        }
        file.insert_unique(&mut required)?;
    }

    fs::create_dir_all(root).map_err(|err| Error::io(root, err))?;
    let stage = staging(root)?;
    let mut moves = Vec::with_capacity(required.len());
    let mut downloads = Vec::with_capacity(required.len());
    for (index, destination) in order.into_iter().enumerate() {
        let mut item = required.remove(&destination).ok_or(Error::ContentChanged)?;
        item.path = stage.path().join(index.to_string());
        moves.push((item.path.clone(), destination));
        downloads.push(item);
    }
    Ok((
        Changes {
            moves,
            stage: Some(stage),
        },
        downloads,
    ))
}

pub(super) async fn install_new(
    client: &Client,
    game_dir: &Path,
    files: Vec<Download>,
    transfers: Option<&download::CatalogTransfers>,
    on_progress: impl Fn(Progress) + Sync,
) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let root = game_dir.to_owned();
    let (changes, downloads) = tokio::task::spawn_blocking(move || prepare_new(&root, files))
        .await
        .map_err(|err| Error::io(game_dir, io::Error::other(err)))??;
    download::catalog::download(client, transfers, downloads, on_progress).await?;
    let root = game_dir.to_owned();
    edit(game_dir, move || {
        for (_, path) in &changes.moves {
            check_target(&root, path)?;
            let dir = path.parent().ok_or(Error::ContentChanged)?;
            fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
        }
        changes.apply()
    })
    .await
}

pub async fn replace_all(
    client: &Client,
    game_dir: &Path,
    kind: ContentKind,
    swaps: &[(ModFile, RemoteFile)],
    on_progress: impl Fn(Progress) + Sync,
) -> Result<()> {
    replace_and_disable(client, game_dir, kind, swaps, [], on_progress).await
}

pub(crate) async fn replace_and_disable<'a>(
    client: &Client,
    game_dir: &Path,
    kind: ContentKind,
    swaps: &[(ModFile, RemoteFile)],
    disable: impl IntoIterator<Item = &'a ModFile>,
    on_progress: impl Fn(Progress) + Sync,
) -> Result<()> {
    let dir = kind.dir(game_dir);
    let mut originals = Vec::with_capacity(swaps.len());
    let mut targets = BTreeMap::new();
    for (old, update) in swaps {
        originals.push(Original::new(&dir, kind, old)?);
        let name = safe_file_name(&update.file_name)?;
        if kind.state(Path::new(name)) != Some(true) {
            return Err(Error::ContentChanged);
        }
        let (file, enabled) = targets.entry(name).or_insert((update, false));
        if file.size != update.size
            || !file.sha1.eq_ignore_ascii_case(&update.sha1)
            || (file.sha1.is_empty() && file.url != update.url)
        {
            return Err(Error::ContentChanged);
        }
        *enabled |= old.enabled;
    }

    let mut changes = Changes::default();
    for file in disable {
        let old = Original::new(&dir, kind, file)?;
        changes.moves.push((
            old.path.clone(),
            dir.join(format!("{}{DISABLED_SUFFIX}", file.file_name)),
        ));
        originals.push(old);
    }
    if originals.is_empty() {
        return Ok(());
    }
    let mut alternatives = Vec::with_capacity(targets.len());
    if !targets.is_empty() {
        let folder = dir.clone();
        let stage = tokio::task::spawn_blocking(move || staging(&folder))
            .await
            .map_err(|err| Error::io(&dir, io::Error::other(err)))??;
        let backup = stage.path().join("previous");
        tokio::fs::create_dir(&backup)
            .await
            .map_err(|err| Error::io(&backup, err))?;
        for (old, _) in swaps {
            changes
                .moves
                .push((dir.join(&old.file_name), backup.join(&old.file_name)));
        }
        let mut downloads = Vec::with_capacity(targets.len());
        for (index, (name, (file, enabled))) in targets.into_iter().enumerate() {
            let mut item = file.download(stage.path())?;
            item.path.set_file_name(index.to_string());
            let active = dir.join(name);
            let inactive = dir.join(format!("{name}{DISABLED_SUFFIX}"));
            let (target, alternate) = if enabled {
                (active, inactive)
            } else {
                (inactive, active)
            };
            changes.moves.push((item.path.clone(), target));
            alternatives.push(alternate);
            downloads.push(item);
        }
        download::download_all(client, downloads, DOWNLOAD_CONCURRENCY, on_progress).await?;
        changes.stage = Some(stage);
    }

    let swaps_len = swaps.len();
    edit(game_dir, move || {
        let mut buffer = Vec::new();
        for old in &originals {
            old.verify(&mut buffer)?;
        }
        let replaced: HashSet<_> = originals[..swaps_len].iter().map(|old| &old.path).collect();
        for alternate in alternatives {
            if !replaced.contains(&alternate) && regular_file(&alternate)?.is_some() {
                return Err(Error::ContentChanged);
            }
        }
        changes.apply()
    })
    .await
}

/// Accept either spelling of the source name and preserve manually disabled files.
pub async fn set_enabled(
    game_dir: &Path,
    kind: ContentKind,
    file_name: &str,
    enabled: bool,
) -> Result<()> {
    set_enabled_many(game_dir, kind, [(file_name, enabled)]).await
}

pub(crate) async fn set_enabled_many<'a>(
    game_dir: &Path,
    kind: ContentKind,
    switches: impl IntoIterator<Item = (&'a str, bool)>,
) -> Result<()> {
    let dir = kind.dir(game_dir);
    let mut choices = Vec::new();
    for (name, enable) in switches {
        let name = safe_file_name(name)?;
        let state = kind.state(Path::new(name)).ok_or(Error::ContentChanged)?;
        let base = base_name(name);
        let active = dir.join(base);
        let inactive = if state {
            dir.join(format!("{base}{DISABLED_SUFFIX}"))
        } else {
            dir.join(name)
        };
        choices.push(if enable {
            (inactive, active)
        } else {
            (active, inactive)
        });
    }
    edit(game_dir, move || {
        let mut changes = Changes::default();
        for (from, to) in choices {
            if regular_file(&from)?.is_some() {
                changes.moves.push((from, to));
            } else if regular_file(&to)?.is_none() {
                return Err(Error::ContentChanged);
            }
        }
        changes.apply()
    })
    .await
}

/// Validate the selection under the same lock as replacements. The desktop
/// caller supplies the system recycle bin operation.
pub async fn remove(
    game_dir: &Path,
    kind: ContentKind,
    file: super::FileRef,
    recycle: impl FnOnce(&Path) -> io::Result<()> + Send + 'static,
) -> Result<()> {
    let dir = kind.dir(game_dir);
    let path = dir.join(safe_file_name(&file.file_name)?);
    let root = game_dir.to_owned();
    if kind.state(&path).is_none() {
        return Err(Error::ContentChanged);
    }
    edit(game_dir, move || {
        crate::fs::check_unlinked(&root, &Path::new(kind.folder()).join(&file.file_name))?;
        if regular_file(&path)?.is_none()
            || !download::hash_file(&path, &mut Vec::new())?.eq_ignore_ascii_case(&file.sha1)
        {
            return Err(Error::ContentChanged);
        }
        recycle(&path).map_err(|err| Error::io(&path, err))?;
        lock_hashes().remove(&path);
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_deduplicates_without_publishing_a_parent_before_its_dependencies() {
        let root = tempfile::tempdir().unwrap();
        let file = |name| Download {
            path: root.path().join(name),
            sha1: "a".repeat(40),
            url: "https://example.com/mod".into(),
            size: 12,
        };
        let (changes, downloads) = prepare_new(
            root.path(),
            vec![
                file("z-library.jar"),
                file("z-library.jar"),
                file("a-parent.jar"),
            ],
        )
        .unwrap();
        assert_eq!(downloads.len(), 2);
        assert!(changes.moves[0].1.ends_with("z-library.jar"));
        assert!(changes.moves[1].1.ends_with("a-parent.jar"));
    }
}
