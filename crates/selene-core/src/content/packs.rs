use super::{Content, ManualDownload};
use crate::cfpack::{self, PackManifest};
use crate::download::Progress;
use crate::instance::Instance;
use crate::loader::LoaderVersion;
use crate::mrpack::{self, ExportOptions, PackIndex};
use crate::{Error, Result};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackFormat {
    Mrpack,
    Curseforge,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub instance: Instance,
    /// Mods the player has to download from the CurseForge website to finish installing a pack.
    pub manual: Vec<ManualDownload>,
    /// The player's own mods couldn't be migrated to the pack's new game version or loader.
    pub mods_left_behind: bool,
}

/// A local pack file in either supported format.
pub enum Pack {
    Modrinth(PackIndex),
    Curseforge(PackManifest),
}

impl Pack {
    pub async fn read(path: &Path) -> Result<Self> {
        let file = path.to_owned();
        tokio::task::spawn_blocking(move || {
            let mut archive = mrpack::open(&file)?;
            let modrinth = archive.index_for_name(mrpack::INDEX_FILE).is_some();
            let curseforge = archive.index_for_name(cfpack::MANIFEST_FILE).is_some();
            let zip = file
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
            if modrinth && (!curseforge || !zip) {
                mrpack::read_index(&mut archive).map(Self::Modrinth)
            } else if curseforge {
                cfpack::read_manifest(&mut archive).map(Self::Curseforge)
            } else {
                Err(Error::InvalidPack("missing modpack index".into()))
            }
        })
        .await
        .map_err(|err| Error::io(path, std::io::Error::other(err)))?
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Modrinth(index) => &index.name,
            Self::Curseforge(manifest) => &manifest.name,
        }
    }

    pub fn game_version(&self) -> Result<&str> {
        match self {
            Self::Modrinth(index) => index.game_version(),
            Self::Curseforge(manifest) => Ok(manifest.game_version()),
        }
    }

    pub fn loader(&self) -> Result<Option<LoaderVersion>> {
        match self {
            Self::Modrinth(index) => index.loader(),
            Self::Curseforge(manifest) => manifest.loader(),
        }
    }

    pub async fn install(
        &self,
        content: &Content<'_>,
        path: &Path,
        game_dir: &Path,
        on_progress: impl Fn(Progress) + Sync,
    ) -> Result<Vec<ManualDownload>> {
        let (files, manual) = self.prepare(content, path, game_dir, on_progress).await?;
        files.install(game_dir).await?;
        Ok(manual)
    }

    pub(super) async fn prepare(
        &self,
        content: &Content<'_>,
        path: &Path,
        game_dir: &Path,
        on_progress: impl Fn(Progress) + Sync,
    ) -> Result<(mrpack::files::Prepared, Vec<ManualDownload>)> {
        match self {
            Self::Modrinth(index) => {
                let (files, skipped) =
                    mrpack::prepare(content.client, path, index, game_dir, on_progress).await?;
                let manual = skipped
                    .iter()
                    .map(|path| ManualDownload::unlinked(path))
                    .collect();
                Ok((files, manual))
            }
            Self::Curseforge(manifest) => {
                cfpack::prepare(
                    content.client,
                    content.curseforge,
                    path,
                    manifest,
                    game_dir,
                    on_progress,
                )
                .await
            }
        }
    }
}

impl Content<'_> {
    pub async fn read_import(&self, path: &Path) -> Result<Pack> {
        let pack = Pack::read(path).await?;
        if let Pack::Curseforge(manifest) = &pack
            && manifest.requires_catalog()
        {
            self.curseforge_api()?;
        }
        Ok(pack)
    }

    pub async fn export_pack(
        &self,
        instance_id: &str,
        created_at: Timestamp,
        path: &Path,
        folders: Vec<String>,
        format: PackFormat,
    ) -> Result<()> {
        let instance = self
            .instances
            .require_created(instance_id, created_at)
            .await?;
        instance.ensure_pack_ready()?;
        let options = ExportOptions {
            name: instance.name,
            game_version: instance.version,
            loader: instance.loader,
            folders,
        };
        let game_dir = self.instances.checked_game_dir(instance_id)?;
        match format {
            PackFormat::Mrpack => mrpack::export(self.client, &game_dir, &options, path).await,
            PackFormat::Curseforge => {
                cfpack::export(self.curseforge_api()?, &game_dir, &options, path).await
            }
        }
    }
}
