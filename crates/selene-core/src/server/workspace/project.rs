use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use super::{MANIFEST, Manifest, archive_error, level_folder, managed, project_path};
use crate::server::{Engine, invalid};
use crate::{Error, Result, archive};

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerArchive {
    pub path: PathBuf,
    name: String,
    engine: Option<Engine>,
    version: Option<String>,
    size: u64,
    modified: Option<u64>,
}

pub(super) fn manifest(zip: &mut ZipArchive<File>) -> Result<Manifest> {
    let entry = zip
        .by_name(MANIFEST)
        .map_err(|_| invalid("incompatibleArchive"))?;
    let bytes =
        crate::fs::read_limited(entry, 16 * 1024).map_err(|_| invalid("incompatibleArchive"))?;
    let value: Manifest =
        serde_json::from_slice(&bytes).map_err(|_| invalid("incompatibleArchive"))?;
    if value.format != 1 || value.version.is_empty() || value.version.len() > 128 {
        return Err(invalid("incompatibleArchive"));
    }
    Ok(value)
}

fn server_prefix(zip: &ZipArchive<File>) -> Result<Option<String>> {
    if zip.index_for_name("server.properties").is_some() {
        return Ok(Some(String::new()));
    }
    let mut prefix = None;
    for name in zip.file_names() {
        let name = name.map_err(|_| invalid("incompatibleArchive"))?;
        let Some(folder) = name
            .strip_suffix("/server.properties")
            .or_else(|| name.strip_suffix("\\server.properties"))
        else {
            continue;
        };
        if !crate::fs::portable_name(folder) || folder == "overrides" {
            continue;
        }
        if prefix.is_some() {
            return Err(invalid("incompatibleArchive"));
        }
        prefix = Some(format!("{folder}/"));
    }
    Ok(prefix)
}

struct Project {
    info: ServerArchive,
    zip: ZipArchive<File>,
    prefix: Option<String>,
}

fn read(path: &Path) -> Result<Option<Project>> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
    {
        return Err(invalid("invalidPath"));
    }
    let meta = path.symlink_metadata().map_err(|e| Error::io(path, e))?;
    if !meta.is_file() || crate::fs::is_link(&meta) {
        return Err(invalid("invalidPath"));
    }
    let mut zip = archive::open(path)?;
    let (manifest, prefix) = if zip.index_for_name(MANIFEST).is_some() {
        (Some(manifest(&mut zip)?), None)
    } else {
        if zip.index_for_name("manifest.json").is_some()
            || zip.index_for_name("modrinth.index.json").is_some()
        {
            return Ok(None);
        }
        let Some(prefix) = server_prefix(&zip)? else {
            return Ok(None);
        };
        (None, Some(prefix))
    };
    let name = manifest
        .as_ref()
        .and_then(|value| value.name.as_deref())
        .filter(|value| !value.trim().is_empty())
        .or_else(|| path.file_stem().and_then(|name| name.to_str()))
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    let info = ServerArchive {
        path: path.to_owned(),
        name,
        engine: manifest.as_ref().map(|value| value.engine),
        version: manifest.map(|value| value.version),
        size: meta.len(),
        modified: meta
            .modified()
            .ok()
            .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
            .and_then(|v| u64::try_from(v.as_millis()).ok()),
    };
    Ok(Some(Project { info, zip, prefix }))
}

pub fn inspect_archive(path: &Path) -> Result<Option<ServerArchive>> {
    match read(path) {
        Ok(project) => Ok(project.map(|project| project.info)),
        Err(Error::InvalidArchive) => Ok(None),
        Err(error) => Err(error),
    }
}

impl ServerArchive {
    pub(in crate::server) fn unpack_into(
        self,
        dir: &Path,
        engine: Engine,
        version: &str,
    ) -> Result<()> {
        let mut project = read(&self.path)
            .map_err(archive_error)?
            .ok_or_else(|| invalid("incompatibleArchive"))?;
        if self != project.info {
            return Err(Error::ContentChanged);
        }
        if self.engine.is_some_and(|expected| expected != engine)
            || self
                .version
                .as_deref()
                .is_some_and(|expected| expected != version)
        {
            return Err(invalid("incompatibleArchive"));
        }
        unpack(&mut project.zip, dir, project.prefix.as_deref())
    }
}

pub(super) fn unpack(zip: &mut ZipArchive<File>, dir: &Path, prefix: Option<&str>) -> Result<()> {
    archive::unpack_under(zip, dir, prefix.unwrap_or_default(), |name| {
        if name == MANIFEST {
            return Ok(false);
        }
        if prefix.is_some() {
            let root = name.split('/').next().unwrap_or_default();
            if managed(root)
                || root.rsplit_once('.').is_some_and(|(_, ext)| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "jar" | "exe" | "cmd" | "bat" | "com" | "sh" | "ps1" | "dll" | "lnk"
                    )
                })
            {
                return Ok(false);
            }
        }
        project_path(name)?;
        Ok(true)
    })
    .map_err(archive_error)?;
    if dir.join("server.properties").is_file() {
        level_folder(dir)?;
    }
    Ok(())
}
