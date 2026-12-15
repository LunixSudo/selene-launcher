use std::collections::HashMap;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use crate::curseforge::CurseForge;
use crate::download::Progress;
use crate::instance::Instance;
use crate::loader::{Loader, LoaderVersion};
use crate::modrinth::{self, Target};
use crate::mods::{self, ContentKind, ModFile, RemoteFile};
use crate::{Error, Result};

use super::{
    Content, InstallPreview, InstallResult, ManualDownload, PlannedFile, ProjectRef, Source,
    curseforge_id, curseforge_loader, loader_for,
};

const PREVIEW_TTL: Duration = Duration::from_secs(120);

#[derive(PartialEq, Eq)]
pub struct InstallRequest {
    pub instance_id: String,
    pub kind: ContentKind,
    pub world: Option<String>,
    pub items: Vec<ProjectRef>,
}

struct Plan {
    files: Vec<(ContentKind, RemoteFile)>,
    preview: InstallPreview,
}

pub(super) struct Previewed {
    request: InstallRequest,
    version: String,
    loader: Option<LoaderVersion>,
    plan: Plan,
    at: Instant,
}

impl Previewed {
    fn matches(&self, request: &InstallRequest, instance: &Instance) -> bool {
        self.request == *request
            && self.version == instance.version
            && self.loader == instance.loader
            && self.at.elapsed() < PREVIEW_TTL
    }
}

impl Content<'_> {
    pub async fn preview_install(&self, request: InstallRequest) -> Result<InstallPreview> {
        let instance = self.instances.require(&request.instance_id).await?;
        let plan = self.plan(&instance, &request).await?;
        let preview = plan.preview.clone();
        let entry = Previewed {
            request,
            version: instance.version,
            loader: instance.loader,
            plan,
            at: Instant::now(),
        };
        *self
            .cache
            .preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(entry);
        Ok(preview)
    }

    fn take_preview(&self, request: &InstallRequest, instance: &Instance) -> Option<Plan> {
        let mut slot = self
            .cache
            .preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        slot.take_if(|entry| entry.matches(request, instance))
            .map(|entry| entry.plan)
    }

    pub async fn install_content(
        &self,
        request: &InstallRequest,
        report: impl Fn(Progress) + Sync,
    ) -> Result<InstallResult> {
        let instance = self.instances.require(&request.instance_id).await?;
        let plan = match self.take_preview(request, &instance) {
            Some(plan) => plan,
            None => self.plan(&instance, request).await?,
        };
        let installed = plan.files.len();
        if installed == 0 && plan.preview.manual.is_empty() {
            return Err(Error::NoCompatibleVersion);
        }

        let root = self.instances.checked_game_dir(&request.instance_id)?;
        let world = if request.kind == ContentKind::DataPack {
            Some(self.content_dir(&request.instance_id, request.kind, request.world.as_deref())?)
        } else {
            None
        };
        mods::install_batch(self.client, &root, world.as_deref(), &plan.files, report).await?;
        Ok(InstallResult {
            installed,
            manual: plan.preview.manual,
        })
    }

    async fn plan(&self, instance: &Instance, request: &InstallRequest) -> Result<Plan> {
        let kind = request.kind;
        let loader = loader_for(instance, kind)?;
        let game_dir = self.content_dir(&request.instance_id, kind, request.world.as_deref())?;
        let present = mods::list(&game_dir, kind).await?;
        let mut modrinth_ids = Vec::new();
        let mut curseforge_ids = Vec::new();
        for project in &request.items {
            match project.source {
                Source::Modrinth => modrinth_ids.push(project.id.clone()),
                Source::Curseforge => curseforge_ids.push(curseforge_id(&project.id)?),
            }
        }
        let mut plan = Plan {
            files: Vec::new(),
            preview: InstallPreview {
                mods: Vec::new(),
                manual: Vec::new(),
            },
        };
        if !modrinth_ids.is_empty() {
            self.plan_modrinth(instance, kind, loader, &present, &modrinth_ids, &mut plan)
                .await?;
        }
        if !curseforge_ids.is_empty() {
            let curseforge = self.curseforge_api()?;
            let installed = self
                .curseforge_matches(curseforge, &game_dir, kind, &present)
                .await?
                .into_values();
            let resolved = curseforge
                .resolve_install(
                    &curseforge_ids,
                    &instance.version,
                    curseforge_loader(kind, loader),
                    installed,
                )
                .await?;
            let mod_ids: Vec<u32> = resolved.files.iter().map(|(id, _)| *id).collect();
            let titles: HashMap<u32, String> = curseforge
                .mods(&mod_ids)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|found| (found.id, found.name))
                .collect();
            for (mod_id, file) in resolved.files {
                plan.preview.mods.push(PlannedFile {
                    title: titles
                        .get(&mod_id)
                        .cloned()
                        .unwrap_or_else(|| file.file_name.clone()),
                    requested: curseforge_ids.contains(&mod_id),
                });
                plan.files.push((kind, file));
            }
            plan.preview.manual = manual_downloads(curseforge, &resolved.manual).await;
        }

        // Requested projects first, then the dependencies they pull in.
        plan.preview.mods.sort_by_key(|planned| !planned.requested);
        Ok(plan)
    }

    /// Adds the picked Modrinth projects and their dependencies to `plan`.
    async fn plan_modrinth(
        &self,
        instance: &Instance,
        kind: ContentKind,
        loader: Option<Loader>,
        present: &[ModFile],
        modrinth_ids: &[String],
        plan: &mut Plan,
    ) -> Result<()> {
        let mut hashes: Vec<String> = present.iter().map(|file| file.sha1.clone()).collect();
        // Dependencies of another kind are nearly always mods, so installed mods count too.
        if kind != ContentKind::Mod && instance.loader.is_some() {
            let game_dir = self.instances.game_dir(&instance.id);
            hashes.extend(
                mods::list(&game_dir, ContentKind::Mod)
                    .await?
                    .into_iter()
                    .map(|file| file.sha1),
            );
        }
        let installed = modrinth::versions_by_hash(self.client, &hashes).await?;
        let instance_loader = loader;
        let target_for = |dependency_kind: ContentKind| match dependency_kind {
            _ if dependency_kind == kind => Some(Target::new(kind, &instance.version, loader)),
            ContentKind::Mod if instance_loader.is_none() => None,
            // Data packs need a world, which only the requested project names.
            ContentKind::DataPack => None,
            _ => Some(Target::new(
                dependency_kind,
                &instance.version,
                instance_loader,
            )),
        };
        let versions = modrinth::resolve_install(
            self.client,
            modrinth_ids,
            kind,
            target_for,
            installed.into_values().map(|version| version.project_id),
        )
        .await?;
        let project_ids: Vec<String> = versions
            .iter()
            .map(|(_, version)| version.project_id.clone())
            .collect();
        let titles: HashMap<String, String> = modrinth::projects(self.client, &project_ids)
            .await?
            .into_iter()
            .map(|project| (project.id, project.title))
            .collect();
        for (file_kind, version) in &versions {
            let Some(file) = version.remote_file() else {
                continue;
            };
            plan.preview.mods.push(PlannedFile {
                title: titles
                    .get(&version.project_id)
                    .cloned()
                    .unwrap_or_else(|| file.file_name.clone()),
                requested: modrinth_ids.contains(&version.project_id),
            });
            plan.files.push((*file_kind, file));
        }
        Ok(())
    }
}

pub(super) async fn manual_downloads(
    curseforge: &CurseForge,
    mod_ids: &[u32],
) -> Vec<ManualDownload> {
    let mut mods = curseforge.mods(mod_ids).await.unwrap_or_default();
    mods.sort_by_key(|info| mod_ids.iter().position(|&id| id == info.id));
    mods.into_iter()
        .map(|info| ManualDownload {
            title: info.name,
            url: format!("{}/files", info.links.website_url),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::Loader;

    #[tokio::test]
    async fn preview_is_scoped_to_the_game_version_loader_world_and_profile() {
        let profile = super::super::tests::Profile::new();
        let content = profile.content();
        let mut instance = profile
            .instances
            .create("Test", "1.21.4", None)
            .await
            .unwrap();
        let request = || InstallRequest {
            instance_id: instance.id.clone(),
            kind: ContentKind::ResourcePack,
            world: None,
            items: vec![],
        };
        content.preview_install(request()).await.unwrap();
        let mut different = request();
        different.world = Some("other".into());
        assert!(content.take_preview(&different, &instance).is_none());
        instance.version = "1.21.5".into();
        assert!(content.take_preview(&request(), &instance).is_none());
        instance.version = "1.21.4".into();
        instance.loader = Some(LoaderVersion {
            loader: Loader::Fabric,
            version: "1".into(),
        });
        assert!(content.take_preview(&request(), &instance).is_none());
        instance.loader = None;
        let other = super::super::tests::Profile::new();
        assert!(
            other
                .content()
                .take_preview(&request(), &instance)
                .is_none()
        );
        assert!(content.take_preview(&request(), &instance).is_some());
        assert!(content.take_preview(&request(), &instance).is_none());
    }
}
