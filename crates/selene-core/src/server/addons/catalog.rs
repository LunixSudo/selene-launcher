//! Preparing a later selection is read-only. Only the next write receives a
//! ticket, bound to the exact server, installed files and resolved downloads.

use std::path::{Path, PathBuf};

use super::{
    Addon, Server, addon_path, curseforge, directory, install_files, invalid, plan_modrinth,
    read_addons,
};
use crate::content::{InstallPreview, PlannedFile, PreviewSlot, ProjectRef, Source};
use crate::mods::{ContentKind, RemoteFile};
use crate::{Error, Result};

pub(super) struct AddonFile {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) file: RemoteFile,
    pub(super) version: Option<crate::modrinth::Version>,
}

struct Prepared {
    server: Server,
    dir: PathBuf,
    project: ProjectRef,
    installed: Vec<Addon>,
    files: Vec<AddonFile>,
}

#[derive(Default)]
pub struct AddonPreviews {
    plans: PreviewSlot<Prepared>,
    pub transfers: crate::download::CatalogTransfers,
}

async fn snapshot(server: &Server, dir: &Path) -> Result<Vec<Addon>> {
    let path = addon_path(server, dir)?;
    match tokio::fs::symlink_metadata(&path).await {
        Ok(m) if m.is_dir() && !crate::fs::is_link(&m) => read_addons(&path).await,
        Ok(_) => Err(invalid("invalidAddonDirectory")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Error::io(path, e)),
    }
}

impl AddonPreviews {
    pub async fn preview(
        &self,
        client: &reqwest::Client,
        api: Option<&crate::curseforge::CurseForge>,
        server: &Server,
        dir: &Path,
        project: ProjectRef,
        queued_files: Option<Vec<Addon>>,
    ) -> Result<InstallPreview> {
        // Use the visible inventory for read-ahead instead of hashing every JAR
        // for each click. Only a fresh inventory from disk can produce a ticket.
        let queued = queued_files.is_some();
        let installed = match queued_files {
            Some(files) => files,
            None => snapshot(server, dir).await?,
        };
        let selected = match project.source {
            Source::Modrinth => {
                plan_modrinth(client, server, &installed, &project.id, None).await?
            }
            Source::Curseforge => {
                curseforge::plan(api, server, &installed, &project.id, None).await?
            }
        };
        // Catalogs supply canonical project IDs. Manual entry also allows slugs
        // and continues to use the direct installer.
        if selected.first().is_none_or(|f| f.id != project.id) {
            return Err(invalid("invalidAddon"));
        }
        let mods = selected
            .iter()
            .enumerate()
            .map(|(i, f)| PlannedFile {
                project: ProjectRef {
                    source: project.source,
                    id: f.id.clone(),
                },
                kind: ContentKind::Mod,
                sha1: f.file.sha1.to_ascii_lowercase(),
                title: if f.title.is_empty() {
                    f.file.file_name.clone()
                } else {
                    f.title.clone()
                },
                requested: i == 0,
            })
            .collect();
        let prefetch = if queued && selected.iter().all(|f| super::valid_download(&f.file)) {
            self.transfers.offer(selected.iter().map(|f| &f.file))
        } else {
            None
        };
        let ticket = (!queued).then(|| {
            self.plans.store(
                &server.id,
                Prepared {
                    server: server.clone(),
                    dir: dir.to_owned(),
                    project,
                    installed,
                    files: selected,
                },
            )
        });
        Ok(InstallPreview {
            ticket,
            prefetch,
            mods,
            manual: Vec::new(),
        })
    }

    pub async fn install(
        &self,
        client: &reqwest::Client,
        server: &Server,
        dir: &Path,
        project: &ProjectRef,
        ticket: u32,
    ) -> Result<Option<String>> {
        let Some(plan) = self.plans.take(ticket, |p| {
            p.dir == dir
                && p.server.id == server.id
                && p.server.engine == server.engine
                && p.server.build == server.build
                && p.server.version == server.version
                && p.project == *project
        }) else {
            return Ok(None);
        };
        if snapshot(server, dir).await? != plan.installed {
            return Ok(None);
        }
        let path = directory(server, dir).await?;
        let mut versions = Vec::new();
        let files = plan
            .files
            .into_iter()
            .map(|item| {
                versions.extend(item.version);
                item.file
            })
            .collect();
        let sha1 = install_files(client, server, &path, files, None, Some(&self.transfers)).await?;
        crate::modrinth::remember_installed(versions);
        Ok(Some(sha1))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Engine, tests::server};
    use super::*;

    #[tokio::test]
    async fn stale_or_misdirected_tickets_never_start_a_download() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let target = server(Engine::Paper);
        let installed = snapshot(&target, dir).await.unwrap();
        assert!(!dir.join("plugins").exists());
        let project = ProjectRef {
            source: Source::Modrinth,
            id: "example".into(),
        };
        let previews = AddonPreviews::default();
        let ticket = previews.plans.store(
            &target.id,
            Prepared {
                server: target.clone(),
                dir: dir.into(),
                project: project.clone(),
                installed,
                files: vec![],
            },
        );
        let client = reqwest::Client::new();
        let mut other = target.clone();
        other.version.push_str(".1");
        assert_eq!(
            previews
                .install(&client, &other, dir, &project, ticket)
                .await
                .unwrap(),
            None
        );
        let other_project = ProjectRef {
            source: Source::Curseforge,
            ..project.clone()
        };
        assert_eq!(
            previews
                .install(&client, &target, dir, &other_project, ticket)
                .await
                .unwrap(),
            None
        );
        let plugins = directory(&target, dir).await.unwrap();
        let path = plugins.join("added.jar");
        tokio::fs::write(&path, b"changed").await.unwrap();
        assert_eq!(
            previews
                .install(&client, &target, dir, &project, ticket)
                .await
                .unwrap(),
            None
        );
        tokio::fs::remove_file(path).await.unwrap();
        assert_eq!(
            previews
                .install(&client, &target, dir, &project, ticket)
                .await
                .unwrap(),
            None
        );
    }
}
