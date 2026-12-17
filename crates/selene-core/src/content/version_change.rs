use super::{Content, ContentUpdate, ProjectRef, Source, VersionChange, display_name};
use crate::download::Progress;
use crate::instance::Instance;
use crate::loader::LoaderVersion;
use crate::modrinth::{self, Target};
use crate::mods::{self, ContentKind, ModFile, RemoteFile};
use crate::{Error, Result};

struct ChangePlan {
    updates: Vec<(ModFile, RemoteFile, ContentUpdate)>,
    incompatible: Vec<(ModFile, String)>,
    unknown: Vec<String>,
}

fn addon_path(file: &ModFile) -> String {
    format!(
        "{}/{}",
        ContentKind::Mod.folder(),
        file.file_name.trim_end_matches(mods::DISABLED_SUFFIX)
    )
}

impl Content<'_> {
    pub async fn preview_version_change(
        &self,
        instance_id: &str,
        version: &str,
        loader: Option<&LoaderVersion>,
    ) -> Result<VersionChange> {
        let plan = self.change_plan(instance_id, version, loader, &[]).await?;
        Ok(VersionChange {
            updated: plan
                .updates
                .into_iter()
                .map(|(_, _, update)| update)
                .collect(),
            incompatible: plan
                .incompatible
                .into_iter()
                .map(|(_, title)| title)
                .collect(),
            unknown: plan.unknown,
        })
    }
    pub async fn change_version(
        &self,
        instance_id: &str,
        version: String,
        loader: Option<LoaderVersion>,
        report: impl Fn(Progress) + Sync,
    ) -> Result<Instance> {
        self.instances
            .require(instance_id)
            .await?
            .ensure_pack_ready()?;
        self.move_mods(instance_id, &version, loader.as_ref(), &[], report)
            .await?;
        self.instances
            .edit(instance_id, |instance| {
                instance.ensure_pack_ready()?;
                instance.version = version;
                instance.loader = loader;
                Ok(())
            })
            .await
    }

    /// Keep a pack's own mods intact when migrating the player's add-ons.
    pub async fn move_mods(
        &self,
        instance_id: &str,
        version: &str,
        loader: Option<&LoaderVersion>,
        skip: &[String],
        report: impl Fn(Progress) + Sync,
    ) -> Result<()> {
        let plan = self.change_plan(instance_id, version, loader, skip).await?;
        let game_dir = self.instances.checked_game_dir(instance_id)?;
        let swaps: Vec<_> = plan
            .updates
            .into_iter()
            .map(|(file, remote, _)| (file, remote))
            .collect();
        mods::replace_all(self.client, &game_dir, ContentKind::Mod, &swaps, report).await?;
        self.follow_renames(instance_id, ContentKind::Mod, None, &swaps)
            .await?;
        for (file, _) in plan.incompatible {
            mods::set_enabled(&game_dir, ContentKind::Mod, &file.file_name, false).await?;
        }
        Ok(())
    }

    pub async fn change_loader_build(
        &self,
        instance_id: &str,
        version: String,
    ) -> Result<Instance> {
        self.instances
            .edit(instance_id, |instance| {
                instance.ensure_pack_ready()?;
                let loader = instance.loader.as_mut().ok_or(Error::NoCompatibleVersion)?;
                loader.version = version;
                Ok(())
            })
            .await
    }

    async fn change_plan(
        &self,
        instance_id: &str,
        version: &str,
        loader: Option<&LoaderVersion>,
        skip: &[String],
    ) -> Result<ChangePlan> {
        let mut plan = ChangePlan {
            updates: Vec::new(),
            incompatible: Vec::new(),
            unknown: Vec::new(),
        };
        let inspection = self.inspect(instance_id, ContentKind::Mod, None).await?;
        let installed = inspection.files;
        let Some(loader) = loader else {
            // Without a loader no mod runs at all.
            plan.incompatible = installed
                .into_iter()
                .filter(|installed| {
                    installed.file.enabled && !skip.contains(&addon_path(&installed.file))
                })
                .map(|installed| {
                    let title = display_name(&installed).to_owned();
                    (installed.file, title)
                })
                .collect();
            return Ok(plan);
        };

        let target = Target::new(ContentKind::Mod, version, Some(loader.loader));
        let current = inspection.versions?;
        let mut builds = modrinth::updates_by_hash(self.client, &current, target).await?;
        // Switched-off mods get the new build too, so turning one on later just works; only
        // switched-on ones are worth a warning when there is none.
        for installed in installed
            .into_iter()
            .filter(|installed| !skip.contains(&addon_path(&installed.file)))
        {
            let title = display_name(&installed).to_owned();
            let build = builds.remove(&installed.file.sha1);
            if build.is_none() && !installed.file.enabled {
                continue;
            }
            match (&installed.project, build) {
                (_, Some(build)) => {
                    let Some(remote) = build.remote_file() else {
                        continue;
                    };
                    if remote.sha1 == installed.file.sha1 {
                        continue;
                    }
                    let update = ContentUpdate {
                        file_name: installed.file.file_name.clone(),
                        title,
                        from: installed.version_number.clone(),
                        to: build.version_number,
                    };
                    plan.updates.push((installed.file, remote, update));
                }
                (
                    Some(ProjectRef {
                        source: Source::Modrinth,
                        ..
                    }),
                    None,
                ) => {
                    plan.incompatible.push((installed.file, title));
                }
                _ => plan.unknown.push(title),
            }
        }
        Ok(plan)
    }
}
