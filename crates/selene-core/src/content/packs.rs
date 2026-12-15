use super::install::manual_downloads;
use super::{Content, ManualDownload};
use crate::cfpack::{self, PackManifest};
use crate::download::Progress;
use crate::instance::Instance;
use crate::loader::LoaderVersion;
use crate::mrpack::{self, ExportOptions, PackIndex};
use crate::{Error, Result};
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
    /// Mods from a CurseForge pack that have to be downloaded from the website.
    pub manual: Vec<ManualDownload>,
    /// The player's own mods could not be moved to the pack's new game version or loader.
    pub mods_left_behind: bool,
}

/// A pack file read from disk, in either format.
pub enum Pack {
    Modrinth(PackIndex),
    Curseforge(PackManifest),
}

impl Pack {
    pub async fn read(path: &Path) -> Result<Self> {
        let is_zip = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
        let file = path.to_owned();
        tokio::task::spawn_blocking(move || {
            if is_zip {
                cfpack::read_manifest(&file).map(Self::Curseforge)
            } else {
                mrpack::read_index(&file).map(Self::Modrinth)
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

    /// Puts the pack's files in the game folder. Returns the add-ons it placed and the mods
    /// that have to be downloaded by hand.
    pub async fn install(
        &self,
        content: &Content<'_>,
        path: &Path,
        game_dir: &Path,
        on_progress: impl Fn(Progress) + Sync,
    ) -> Result<(Vec<String>, Vec<ManualDownload>)> {
        match self {
            Self::Modrinth(index) => {
                let (addons, skipped) =
                    mrpack::install(content.client, path, index, game_dir, on_progress).await?;
                let manual = skipped
                    .iter()
                    .map(|path| ManualDownload::unlinked(path))
                    .collect();
                Ok((addons, manual))
            }
            Self::Curseforge(manifest) => {
                let curseforge = content.curseforge_api()?;
                let installed = cfpack::install(
                    content.client,
                    curseforge,
                    path,
                    manifest,
                    game_dir,
                    on_progress,
                )
                .await?;
                let manual = manual_downloads(curseforge, &installed.manual).await;
                Ok((installed.addons, manual))
            }
        }
    }
}

impl Content<'_> {
    pub async fn export_pack(
        &self,
        instance_id: &str,
        path: &Path,
        folders: Vec<String>,
        format: PackFormat,
    ) -> Result<()> {
        let instance = self.instances.require(instance_id).await?;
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
