use std::collections::HashSet;

use crate::download::Progress;
use crate::instance::Instance;
use crate::loader::{Loader, LoaderVersion};
use crate::modrinth::{self, Target};
use crate::mods::{self, ContentKind, ModFile, RemoteFile};
use crate::{Error, Result};

use super::{
    Content, InstallPreview, InstallResult, ManualDownload, PlannedFile, ProjectRef, Source,
    curseforge_id, loader_for,
};

#[derive(PartialEq, Eq)]
pub struct InstallRequest {
    pub instance_id: String,
    pub kind: ContentKind,
    pub world: Option<String>,
    pub items: Vec<ProjectRef>,
}

struct Plan {
    already_present: bool,
    versions: Vec<modrinth::Version>,
    files: Vec<(ContentKind, RemoteFile)>,
    preview: InstallPreview,
}

pub(super) struct Previewed {
    request: InstallRequest,
    created_at: jiff::Timestamp,
    version: String,
    loader: Option<LoaderVersion>,
    plan: Plan,
}

impl Previewed {
    fn matches(&self, request: &InstallRequest, instance: &Instance) -> bool {
        self.request == *request
            && self.created_at == instance.created_at
            && self.version == instance.version
            && self.loader == instance.loader
    }
}

impl Content<'_> {
    /// A later selection may overlap a download. It can inform the user now, but
    /// must neither replace the active plan nor authorize a write to a stale folder.
    pub async fn inspect_install(&self, request: &InstallRequest) -> Result<InstallPreview> {
        let instance = self.instances.require(&request.instance_id).await?;
        let mut plan = self.plan(&instance, request).await?;
        plan.preview.prefetch = self
            .cache
            .transfers
            .offer(plan.files.iter().map(|(_, file)| file));
        Ok(plan.preview)
    }

    pub async fn preview_install(&self, request: InstallRequest) -> Result<InstallPreview> {
        let instance = self.instances.require(&request.instance_id).await?;
        let plan = self.plan(&instance, &request).await?;
        let mut preview = plan.preview.clone();
        let entry = Previewed {
            request,
            created_at: instance.created_at,
            version: instance.version,
            loader: instance.loader,
            plan,
        };
        preview.ticket = Some(self.cache.preview.store(&instance.id, entry));
        Ok(preview)
    }

    fn take_preview(
        &self,
        request: &InstallRequest,
        instance: &Instance,
        ticket: u32,
    ) -> Option<Plan> {
        self.cache
            .preview
            .take(ticket, |entry| entry.matches(request, instance))
            .map(|entry| entry.plan)
    }

    /// A catalog confirmation only covers its exact plan. If it expired, ask
    /// the UI to check the new files before starting any downloads.
    pub async fn install_content(
        &self,
        request: &InstallRequest,
        ticket: Option<u32>,
        report: impl Fn(Progress) + Sync,
    ) -> Result<Option<InstallResult>> {
        let instance = self.instances.require(&request.instance_id).await?;
        let plan = match ticket {
            Some(ticket) => {
                let Some(plan) = self.take_preview(request, &instance, ticket) else {
                    return Ok(None);
                };
                plan
            }
            None => self.plan(&instance, request).await?,
        };
        let installed = plan.files.len();
        if installed == 0 && plan.preview.manual.is_empty() && !plan.already_present {
            return Err(Error::NoCompatibleVersion);
        }

        let root = self.instances.checked_game_dir(&request.instance_id)?;
        let world = if request.kind == ContentKind::DataPack {
            Some(self.content_dir(&request.instance_id, request.kind, request.world.as_deref())?)
        } else {
            None
        };
        mods::install_batch(
            self.client,
            &root,
            world.as_deref(),
            &plan.files,
            Some(&self.cache.transfers),
            report,
        )
        .await?;
        // install_batch has now verified every published (or reused) file by hash.
        modrinth::remember_installed(plan.versions);
        if let Some(api) = self.curseforge {
            for file in &plan.preview.mods {
                if file.project.source == Source::Curseforge
                    && let Ok(id) = file.project.id.parse()
                {
                    api.remember_installed(&file.sha1, id);
                }
            }
        }
        Ok(Some(InstallResult {
            installed,
            manual: plan.preview.manual,
        }))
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
            already_present: !request.items.is_empty(),
            versions: Vec::new(),
            files: Vec::new(),
            preview: InstallPreview {
                ticket: None,
                prefetch: None,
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
                .into_values()
                .collect::<HashSet<_>>();
            plan.already_present &= curseforge_ids.iter().all(|id| installed.contains(id));
            let resolved = curseforge
                .resolve_install(
                    &curseforge_ids,
                    kind,
                    &instance.version,
                    loader,
                    installed,
                    async {
                        let mods = self.related_mods(instance, kind).await?;
                        let game = self.instances.checked_game_dir(&instance.id)?;
                        Ok(self
                            .curseforge_matches(curseforge, &game, ContentKind::Mod, &mods)
                            .await?
                            .into_values()
                            .collect())
                    },
                )
                .await?;
            for (mod_id, file_kind, file) in resolved.files {
                plan.preview.mods.push(PlannedFile {
                    project: ProjectRef {
                        source: Source::Curseforge,
                        id: mod_id.to_string(),
                    },
                    kind: file_kind,
                    sha1: file.sha1.clone(),
                    title: resolved
                        .projects
                        .get(&mod_id)
                        .map_or_else(|| file.file_name.clone(), |p| p.name.clone()),
                    requested: curseforge_ids.contains(&mod_id),
                });
                plan.files.push((file_kind, file));
            }
            plan.preview.manual = resolved
                .manual
                .iter()
                .map(|&id| ManualDownload::curseforge(id, None, resolved.projects.get(&id)))
                .collect();
        }

        // Publish dependencies before their parent. After an interrupted commit,
        // seeing the requested project on disk means its dependencies are there too.
        let requested: HashSet<_> = plan
            .preview
            .mods
            .iter()
            .filter(|file| file.requested)
            .map(|file| file.sha1.as_str())
            .collect();
        plan.files
            .sort_by_key(|(_, file)| requested.contains(file.sha1.as_str()));
        // The confirmation dialog still shows the requested projects first.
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
        let hashes: Vec<String> = present.iter().map(|file| file.sha1.clone()).collect();
        let installed = modrinth::versions_by_hash(self.client, &hashes).await?;
        let related = async {
            let hashes = self
                .related_mods(instance, kind)
                .await?
                .into_iter()
                .map(|file| file.sha1)
                .collect::<Vec<_>>();
            Ok(modrinth::versions_by_hash(self.client, &hashes)
                .await?
                .into_values()
                .map(|v| v.project_id)
                .collect())
        };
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
        let resolved = modrinth::resolve_install(
            self.client,
            modrinth_ids,
            kind,
            target_for,
            installed,
            related,
        )
        .await?;
        plan.already_present &= resolved.already_present;
        for (file_kind, version) in resolved.versions {
            let Some(file) = version.remote_file() else {
                continue;
            };
            plan.preview.mods.push(PlannedFile {
                project: ProjectRef {
                    source: Source::Modrinth,
                    id: version.project_id.clone(),
                },
                kind: file_kind,
                sha1: file.sha1.clone(),
                title: resolved
                    .titles
                    .get(&version.project_id)
                    .cloned()
                    .unwrap_or_else(|| version.name.clone()),
                requested: modrinth_ids.contains(&version.project_id),
            });
            plan.files.push((file_kind, file));
            plan.versions.push(version);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::Loader;

    #[tokio::test]
    #[ignore = "queries Modrinth and installs a resource pack and its mod into a temporary instance"]
    async fn live_resource_pack_depends_on_a_mod() {
        let profile = super::super::tests::Profile::new();
        let client = crate::http::client().unwrap();
        let content = Content {
            client: &client,
            ..profile.content()
        };
        let instance = profile
            .instances
            .create(
                "Test",
                "26.4.1",
                Some(LoaderVersion {
                    loader: Loader::Fabric,
                    version: "0.20.1".into(),
                }),
            )
            .await
            .unwrap();
        let pack = ContentKind::ResourcePack;
        let request = |id: &str| InstallRequest {
            instance_id: instance.id.clone(),
            kind: pack,
            world: None,
            items: vec![ProjectRef {
                source: Source::Modrinth,
                id: id.into(),
            }],
        };
        let sodium = "AANobbMI";
        let translations = "yfDziwn1";
        let preview = content
            .preview_install(request(translations))
            .await
            .unwrap();
        assert!(
            preview
                .mods
                .iter()
                .any(|f| f.kind == ContentKind::Mod && f.project.id == sodium && !f.requested),
            "{preview:?}"
        );
        assert_eq!(
            content
                .install_content(&request(translations), preview.ticket, |_| {})
                .await
                .unwrap()
                .unwrap()
                .installed,
            2
        );
        let load = || content.installed_content(&instance.id, pack, None);
        let files = load().await.unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].issues.is_empty(), "{:?}", files[0].issues);
        let game = profile.instances.game_dir(&instance.id);
        let file = mods::list(&game, ContentKind::Mod).await.unwrap().remove(0);
        mods::set_enabled(&game, ContentKind::Mod, &file.file_name, false)
            .await
            .unwrap();
        assert!(matches!(
            &load().await.unwrap()[0].issues[..],
            [super::super::Issue::DisabledDependency { .. }]
        ));
        std::fs::remove_file(
            ContentKind::Mod
                .dir(&game)
                .join(format!("{}.disabled", file.file_name)),
        )
        .unwrap();
        assert!(matches!(
            &load().await.unwrap()[0].issues[..],
            [super::super::Issue::Requires { .. }]
        ));
        for count in [1, 0] {
            let result = content
                .install_content(&request(sodium), None, |_| {})
                .await
                .unwrap()
                .unwrap();
            assert_eq!(result.installed, count);
            assert!(load().await.unwrap()[0].issues.is_empty());
            assert_eq!(mods::list(&game, ContentKind::Mod).await.unwrap().len(), 1);
        }
    }

    #[tokio::test]
    #[ignore = "queries Modrinth and downloads two add-ons with a shared library to a temporary instance"]
    async fn live_catalog_shared_dependency() {
        let profile = super::super::tests::Profile::new();
        let client = crate::http::client().unwrap();
        let content = Content {
            client: &client,
            ..profile.content()
        };
        let instance = profile
            .instances
            .create(
                "Test",
                "1.21.4",
                Some(LoaderVersion {
                    loader: Loader::Fabric,
                    version: "0.16.10".into(),
                }),
            )
            .await
            .unwrap();
        let request = |id: &str| InstallRequest {
            instance_id: instance.id.clone(),
            kind: ContentKind::Mod,
            world: None,
            items: vec![ProjectRef {
                source: Source::Modrinth,
                id: id.into(),
            }],
        };
        // Sodium Extra and Reese's Sodium Options both require Sodium.
        let first = || request("PtjYWJkn");
        let second = || request("Bh37bMuy");
        let shared = |p: &InstallPreview| {
            p.mods
                .iter()
                .any(|f| f.project.id == "AANobbMI" && !f.requested)
        };
        let plan = content.preview_install(first()).await.unwrap();
        let upcoming = content.inspect_install(&second()).await.unwrap();
        assert!(shared(&plan) && shared(&upcoming) && upcoming.ticket.is_none());
        let installed = content
            .install_content(&first(), plan.ticket, |_| {})
            .await
            .unwrap()
            .unwrap();
        assert_eq!(installed.installed, plan.mods.len());
        let next = content.preview_install(second()).await.unwrap();
        assert!(!shared(&next));
        assert!(
            next.mods
                .iter()
                .any(|f| f.requested && f.project.id == "Bh37bMuy")
        );
        content
            .install_content(&second(), next.ticket, |_| {})
            .await
            .unwrap()
            .unwrap();
        let files = content
            .installed_projects(&instance.id, ContentKind::Mod, None, Some(Source::Modrinth))
            .await
            .unwrap();
        for id in ["PtjYWJkn", "Bh37bMuy", "AANobbMI"] {
            assert!(files.contains_key(&format!("modrinth:{id}")));
        }
        let on_disk = mods::list(&profile.instances.game_dir(&instance.id), ContentKind::Mod)
            .await
            .unwrap();
        assert_eq!(on_disk.len(), plan.mods.len() + next.mods.len());
    }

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
        let ticket = content
            .preview_install(request())
            .await
            .unwrap()
            .ticket
            .unwrap();
        assert!(
            content
                .inspect_install(&request())
                .await
                .unwrap()
                .ticket
                .is_none()
        );
        assert!(
            content
                .take_preview(&request(), &instance, ticket.wrapping_add(1))
                .is_none()
        );
        let mut different = request();
        different.world = Some("other".into());
        assert!(
            content
                .take_preview(&different, &instance, ticket)
                .is_none()
        );
        let mut recreated = instance.clone();
        recreated.created_at = jiff::Timestamp::UNIX_EPOCH;
        assert!(
            content
                .take_preview(&request(), &recreated, ticket)
                .is_none()
        );
        instance.version = "1.21.5".into();
        assert!(
            content
                .take_preview(&request(), &instance, ticket)
                .is_none()
        );
        instance.version = "1.21.4".into();
        instance.loader = Some(LoaderVersion {
            loader: Loader::Fabric,
            version: "1".into(),
        });
        assert!(
            content
                .take_preview(&request(), &instance, ticket)
                .is_none()
        );
        instance.loader = None;
        let other = super::super::tests::Profile::new();
        assert!(
            other
                .content()
                .take_preview(&request(), &instance, ticket)
                .is_none()
        );
        assert!(
            content
                .take_preview(&request(), &instance, ticket)
                .is_some()
        );
        assert!(
            content
                .take_preview(&request(), &instance, ticket)
                .is_none()
        );
    }

    #[tokio::test]
    async fn stale_confirmation_never_installs_a_replacement_plan() {
        let profile = super::super::tests::Profile::new();
        let content = profile.content();
        let instance = profile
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
        let old = content.preview_install(request()).await.unwrap().ticket;
        let current = content.preview_install(request()).await.unwrap().ticket;
        assert_ne!(old, current);
        assert!(
            content
                .install_content(&request(), old, |_| panic!())
                .await
                .unwrap()
                .is_none()
        );
        // The rejected ticket didn't consume the newer plan.
        assert!(matches!(
            content
                .install_content(&request(), current, |_| panic!())
                .await,
            Err(Error::NoCompatibleVersion)
        ));
        assert!(
            content
                .install_content(&request(), current, |_| panic!())
                .await
                .unwrap()
                .is_none()
        );
    }
}
