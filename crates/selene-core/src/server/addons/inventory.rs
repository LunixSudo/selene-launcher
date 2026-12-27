use std::collections::HashMap;
use std::path::Path;

use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use super::{Addon, Server, directory, invalid, jar_name, move_new};
use crate::content::Source;
use crate::curseforge::{self, CurseForge, File};
use crate::modrinth::{self, Version};
use crate::{Error, Result, download};

#[derive(Serialize)]
pub struct Report {
    matches: Vec<Match>,
    failed: Vec<Source>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Match {
    sha1: String,
    source: Source,
    project: String,
    title: String,
    icon_url: Option<String>,
    version: String,
    update: Option<Release>,
}

#[derive(Serialize)]
struct Release {
    id: String,
    label: String,
}

#[derive(Deserialize)]
pub struct Update {
    pub file: Addon,
    pub source: Source,
    pub project: String,
    pub release: String,
}

impl Addon {
    pub(super) fn filename(&self) -> String {
        if self.enabled {
            self.name.clone()
        } else {
            format!("{}.disabled", self.name)
        }
    }

    pub(super) async fn inspect(path: &Path, name: String, enabled: bool) -> Result<Self> {
        crate::fs::check_unlinked(
            path.parent().ok_or_else(|| invalid("invalidPath"))?,
            Path::new(path.file_name().ok_or_else(|| invalid("invalidPath"))?),
        )?;
        let size = tokio::fs::metadata(path)
            .await
            .map_err(|e| Error::io(path, e))?
            .len();
        if size > 128 * 1024 * 1024 {
            return Ok(Self {
                name,
                enabled,
                sha1: download::sha1_file(path).await?,
                fingerprint: None,
            });
        }
        let path = path.to_owned();
        let (sha1, fingerprint) = tokio::task::spawn_blocking(move || {
            let data = std::fs::File::open(&path)
                .and_then(|f| crate::fs::read_limited(f, 128 * 1024 * 1024))
                .map_err(|e| Error::io(&path, e))?;
            Ok::<_, Error>((
                download::hex(&Sha1::digest(&data)),
                Some(curseforge::fingerprint_owned(data)),
            ))
        })
        .await
        .map_err(|_| invalid("invalidAddon"))??;
        Ok(Self {
            name,
            enabled,
            sha1,
            fingerprint,
        })
    }

    pub(super) async fn checked_path(&self, path: &Path) -> Result<std::path::PathBuf> {
        if !jar_name(&self.name) {
            return Err(invalid("invalidAddon"));
        }
        let name = self.filename();
        crate::fs::check_unlinked(path, Path::new(&name))?;
        let source = path.join(&name);
        if !source.is_file() || download::sha1_file(&source).await? != self.sha1 {
            return Err(invalid("staleAddon"));
        }
        Ok(source)
    }

    pub(super) async fn archive(&self, path: &Path) -> Result<std::path::PathBuf> {
        let source = self.checked_path(path).await?;
        let history = crate::server::workspace::history(
            path.parent().ok_or_else(|| invalid("invalidPath"))?,
        )?;
        let slot = tempfile::Builder::new()
            .prefix("addon-")
            .tempdir_in(&history)
            .map_err(|e| Error::io(&history, e))?;
        let dest = slot.path().join(self.filename());
        move_new(&source, &dest)?;
        let _ = slot.keep();
        Ok(dest)
    }
}

pub async fn remove_addon(server: &Server, dir: &Path, file: &Addon) -> Result<()> {
    file.archive(&directory(server, dir).await?).await?;
    Ok(())
}

pub async fn inspect_addons(
    client: &Client,
    api: Option<&CurseForge>,
    server: &Server,
    files: &[Addon],
) -> Result<Report> {
    if files.len() > 4096
        || files
            .iter()
            .any(|f| f.sha1.len() != 40 || !f.sha1.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(invalid("invalidAddon"));
    }
    let mut report = Report {
        matches: vec![],
        failed: vec![],
    };
    if files.is_empty() {
        return Ok(report);
    }
    let (mr, cf) = tokio::join!(
        modrinth_matches(client, server, files),
        curseforge_matches(api, server, files)
    );
    match mr {
        Ok((found, complete)) => {
            report.matches.extend(found);
            if !complete {
                report.failed.push(Source::Modrinth);
            }
        }
        Err(_) => report.failed.push(Source::Modrinth),
    }
    match cf {
        Ok(found) => report.matches.extend(found),
        Err(_) => report.failed.push(Source::Curseforge),
    }
    Ok(report)
}

pub(super) fn newer_modrinth(current: &Version, next: &Version) -> bool {
    current.project_id == next.project_id
        && next.version_type == "release"
        && next.id != current.id
        && current
            .date_published
            .zip(next.date_published)
            .is_some_and(|(a, b)| b > a)
}

async fn modrinth_matches(
    client: &Client,
    server: &Server,
    files: &[Addon],
) -> Result<(Vec<Match>, bool)> {
    let target = server.addon_target()?;
    let hashes: Vec<_> = files.iter().map(|f| f.sha1.clone()).collect();
    let known = modrinth::versions_by_hash(client, &hashes).await?;
    if known.is_empty() {
        return Ok((Vec::new(), true));
    }
    let ids: Vec<_> = known.values().map(|v| v.project_id.clone()).collect();
    // If artwork or update checks fail, keep verified matches marked as installed. Otherwise a
    // retry after an interrupted install can add the same plugin twice.
    let (projects, updates) = tokio::join!(
        modrinth::projects(client, &ids),
        modrinth::updates_by_hash(client, &known, target)
    );
    let complete = projects.is_ok() && updates.is_ok();
    let projects: HashMap<_, _> = projects
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.id.clone(), p))
        .collect();
    let updates = updates.unwrap_or_default();
    let mut found = Vec::new();
    for (hash, current) in known {
        let project = projects.get(&current.project_id);
        let update = updates
            .get(&hash)
            .filter(|v| {
                target.accepts(v) && newer_modrinth(&current, v) && v.remote_file().is_some()
            })
            .map(|v| Release {
                id: v.id.clone(),
                label: v.version_number.clone(),
            });
        found.push(Match {
            sha1: hash,
            source: Source::Modrinth,
            title: project.map_or_else(|| current.project_id.clone(), |p| p.title.clone()),
            project: current.project_id,
            icon_url: project.and_then(|p| p.icon_url.clone()),
            version: current.version_number,
            update,
        });
    }
    Ok((found, complete))
}

pub(super) fn newer_curseforge(current: &File, next: &File) -> bool {
    current.mod_id == next.mod_id
        && next.id != current.id
        && next.download_url.is_some()
        && current
            .file_date
            .as_ref()
            .zip(next.file_date.as_ref())
            .is_some_and(|(a, b)| b > a)
}

async fn curseforge_matches(
    api: Option<&CurseForge>,
    server: &Server,
    files: &[Addon],
) -> Result<Vec<Match>> {
    let Some(api) = api else {
        return Ok(vec![]);
    };
    let (class, loader) = server.curseforge_target()?;
    let fingerprints: Vec<_> = files.iter().filter_map(|f| f.fingerprint).collect();
    let known = api.files_by_fingerprint(&fingerprints).await?;
    if known.is_empty() {
        return Ok(vec![]);
    }
    let ids: Vec<_> = known.values().map(|f| f.file_id).collect();
    let projects: Vec<_> = known.values().map(|f| f.mod_id).collect();
    let (current, projects) = tokio::try_join!(api.files(&ids), api.mods(&projects))?;
    let mut installed = HashMap::new();
    for file in current {
        if let Some(hash) = file.sha1()
            && files.iter().any(|f| {
                f.sha1.eq_ignore_ascii_case(hash)
                    && f.fingerprint
                        .and_then(|print| known.get(&print))
                        .is_some_and(|matched| {
                            matched.file_id == file.id && matched.mod_id == file.mod_id
                        })
            })
        {
            installed.insert(file.mod_id, (hash.to_ascii_lowercase(), file));
        }
    }
    stream::iter(projects.into_iter().filter_map(|p| {
        if p.class_id != Some(class) {
            return None;
        }
        let (sha1, old) = installed.remove(&p.id)?;
        Some(async move {
            let update = api
                .compatible_files(p.id, &server.version, loader)
                .await?
                .into_iter()
                .find(|f| server.accepts(f, p.id))
                .filter(|f| newer_curseforge(&old, f))
                .map(|f| Release {
                    id: f.id.to_string(),
                    label: f.display_name,
                });
            Ok::<_, Error>(Match {
                sha1,
                source: Source::Curseforge,
                project: p.id.to_string(),
                title: p.name,
                icon_url: p.logo.map(|l| l.thumbnail_url),
                version: old.display_name,
                update,
            })
        })
    }))
    .buffer_unordered(4)
    .try_collect()
    .await
}
