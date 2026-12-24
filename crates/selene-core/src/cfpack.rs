//! CurseForge modpack zips: `manifest.json` lists mods by project and file id, everything else
//! sits in `overrides/`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::content::ManualDownload;
use crate::curseforge::{self, CurseForge};
use crate::download::{Download, Progress};
use crate::loader::{Loader, LoaderVersion};
use crate::mods::ContentKind;
use crate::mrpack::{self, ExportOptions};
use crate::{Error, Result, mods};

pub(crate) const MANIFEST_FILE: &str = "manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackManifest {
    minecraft: Minecraft,
    manifest_type: String,
    manifest_version: u32,
    pub name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    files: Vec<ManifestFile>,
    #[serde(default)]
    overrides: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Minecraft {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<ModLoader>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ModLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestFile {
    #[serde(rename = "projectID")]
    project_id: u32,
    #[serde(rename = "fileID")]
    file_id: u32,
    #[serde(default = "required_by_default")]
    required: bool,
}

fn required_by_default() -> bool {
    true
}

impl PackManifest {
    pub(crate) fn requires_catalog(&self) -> bool {
        self.files.iter().any(|file| file.required)
    }

    pub fn game_version(&self) -> &str {
        &self.minecraft.version
    }

    pub fn loader(&self) -> Result<Option<LoaderVersion>> {
        let loaders = &self.minecraft.mod_loaders;
        let Some(primary) = loaders
            .iter()
            .find(|loader| loader.primary)
            .or_else(|| loaders.first())
        else {
            return Ok(None);
        };
        let (name, version) = primary
            .id
            .split_once('-')
            .ok_or_else(|| Error::InvalidPack(format!("unknown loader {}", primary.id)))?;
        let loader = match name {
            "fabric" => Loader::Fabric,
            "quilt" => Loader::Quilt,
            "forge" => Loader::Forge,
            "neoforge" => Loader::NeoForge,
            other => return Err(Error::UnsupportedLoader(other.to_owned())),
        };
        Ok(Some(LoaderVersion {
            loader,
            version: version.to_owned(),
        }))
    }
}

pub(crate) fn read_manifest(archive: &mut zip::ZipArchive<std::fs::File>) -> Result<PackManifest> {
    let manifest: PackManifest = mrpack::read_pack_json(archive, MANIFEST_FILE)?;
    if manifest.manifest_version != 1 {
        return Err(Error::InvalidPack(format!(
            "unsupported manifest version {}",
            manifest.manifest_version
        )));
    }
    if manifest.manifest_type != "minecraftModpack" {
        return Err(Error::InvalidPack(format!(
            "unexpected manifest type {}",
            manifest.manifest_type
        )));
    }
    Ok(manifest)
}

pub(crate) async fn prepare(
    client: &Client,
    curseforge: Option<&CurseForge>,
    pack: &Path,
    manifest: &PackManifest,
    game_dir: &Path,
    on_progress: impl Fn(Progress) + Sync,
) -> Result<(mrpack::files::Prepared, Vec<ManualDownload>)> {
    let (downloads, manual) = if manifest.requires_catalog() {
        let api = curseforge.ok_or(Error::CurseForgeUnavailable)?;
        let (ids, project_ids): (Vec<_>, Vec<_>) = manifest
            .files
            .iter()
            .filter(|file| file.required)
            .map(|file| (file.file_id, file.project_id))
            .unzip();
        let (files, projects) = tokio::try_join!(api.files(&ids), api.mods(&project_ids))?;
        resolve_files(manifest, files, projects, game_dir)?
    } else {
        (Vec::new(), Vec::new())
    };
    let folder = manifest.overrides.trim_matches('/');
    let overrides = if folder.is_empty() {
        mrpack::OVERRIDES
    } else {
        folder
    };
    let pending =
        mrpack::files::prepare(client, pack, game_dir, &[overrides], downloads, on_progress)
            .await?;
    Ok((pending, manual))
}

fn resolve_files(
    manifest: &PackManifest,
    files: Vec<curseforge::File>,
    projects: Vec<curseforge::Mod>,
    game_dir: &Path,
) -> Result<(Vec<Download>, Vec<ManualDownload>)> {
    let files: HashMap<_, _> = files.into_iter().map(|file| (file.id, file)).collect();
    let projects: HashMap<_, _> = projects
        .into_iter()
        .map(|project| (project.id, project))
        .collect();
    let mut downloads = Vec::new();
    let mut manual = Vec::new();
    let mut seen = HashSet::new();
    for entry in manifest.files.iter().filter(|file| file.required) {
        let info = projects.get(&entry.project_id);
        let file = files.get(&entry.file_id);
        if file.is_some_and(|file| file.mod_id != entry.project_id) {
            return Err(Error::InvalidPack("file belongs to another project".into()));
        }
        let kind = info
            .and_then(|project| project.class_id)
            .map_or(ContentKind::Mod, curseforge::kind_of_class);
        if let Some(remote) = file.and_then(curseforge::File::remote_file)
            && kind.state(Path::new(&remote.file_name)) == Some(true)
        {
            downloads.push(remote.download(&kind.dir(game_dir))?);
        } else {
            let item = ManualDownload::curseforge(entry.project_id, file.map(|file| file.id), info);
            if seen.insert(item.url.clone()) {
                manual.push(item);
            }
        }
    }
    Ok((downloads, manual))
}

/// Writes the instance as a CurseForge modpack. Mods CurseForge does not know are copied in.
pub async fn export(
    curseforge: &CurseForge,
    game_dir: &Path,
    options: &ExportOptions,
    out: &Path,
) -> Result<()> {
    let mut fingerprinted = Vec::new();
    for file in mods::list(game_dir, ContentKind::Mod)
        .await?
        .into_iter()
        .filter(|file| file.enabled)
    {
        let print = curseforge
            .mod_fingerprint(game_dir, ContentKind::Mod, &file)
            .await?;
        fingerprinted.push((file.file_name, print));
    }
    let fingerprints: Vec<u32> = fingerprinted.iter().map(|(_, print)| *print).collect();
    let known = curseforge.files_by_fingerprint(&fingerprints).await?;

    let mut files = Vec::new();
    let mut copied = Vec::new();
    for (file_name, print) in fingerprinted {
        match known.get(&print) {
            Some(file) => files.push(ManifestFile {
                project_id: file.mod_id,
                file_id: file.file_id,
                required: true,
            }),
            None => copied.push(PathBuf::from("mods").join(file_name)),
        }
    }

    let mod_loaders = options
        .loader
        .iter()
        .map(|loader| {
            let name = match loader.loader {
                Loader::Fabric => "fabric",
                Loader::Quilt => "quilt",
                Loader::Forge => "forge",
                Loader::NeoForge => "neoforge",
            };
            ModLoader {
                id: format!("{name}-{}", loader.version),
                primary: true,
            }
        })
        .collect();
    let manifest = PackManifest {
        minecraft: Minecraft {
            version: options.game_version.clone(),
            mod_loaders,
        },
        manifest_type: "minecraftModpack".to_owned(),
        manifest_version: 1,
        name: options.name.clone(),
        version: "1.0.0".to_owned(),
        author: String::new(),
        files,
        overrides: "overrides".to_owned(),
    };

    let manifest = serde_json::to_vec_pretty(&manifest)?;
    mrpack::write_pack(
        out,
        MANIFEST_FILE,
        manifest,
        game_dir,
        copied,
        &options.folders,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(loader: &str) -> PackManifest {
        serde_json::from_value(serde_json::json!({
            "minecraft": { "version": "1.21.1", "modLoaders": [{ "id": loader, "primary": true }] },
            "manifestType": "minecraftModpack",
            "manifestVersion": 1,
            "name": "Pack",
            "files": [{ "projectID": 1, "fileID": 2 }],
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn a_pack_round_trips_enabled_mods_and_only_the_selected_folders() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("game");
        let target = dir.path().join("target");
        let path = dir.path().join("out.zip");
        for name in ["config", "mods", "saves/world", "shaderpacks"] {
            std::fs::create_dir_all(game.join(name)).unwrap();
        }
        let included = [("config/last.toml", "ok"), ("mods/local.jar", "local")];
        let excluded = [
            "saves/world/level.dat",
            "mods/off.jar.disabled",
            "shaderpacks/blue.zip",
        ];
        for (file, data) in included {
            std::fs::write(game.join(file), data).unwrap();
        }
        for file in excluded {
            std::fs::write(game.join(file), "not exported").unwrap();
        }

        let api =
            CurseForge::fixture(&[("/fingerprints/432", br#"{"data":{"exactMatches":[]}}"#)]).await;
        let options = ExportOptions {
            name: "Проверка".into(),
            game_version: "1.21.4".into(),
            loader: Some(LoaderVersion {
                loader: Loader::Fabric,
                version: "0.17.3".into(),
            }),
            folders: vec!["config".into()],
        };
        export(&api, &game, &options, &path).await.unwrap();
        let pack = crate::content::Pack::read(&path).await.unwrap();
        assert_eq!(pack.name(), options.name);
        assert_eq!(pack.game_version().unwrap(), options.game_version);
        assert_eq!(pack.loader().unwrap(), options.loader);
        let crate::content::Pack::Curseforge(manifest) = pack else {
            panic!("expected a CurseForge manifest");
        };
        assert!(manifest.files.is_empty());
        let client = Client::builder().no_proxy().build().unwrap();
        let (files, manual) = prepare(&client, None, &path, &manifest, &target, |_| {})
            .await
            .unwrap();
        assert!(manual.is_empty());
        files.install(&target).await.unwrap();
        for (file, data) in included {
            assert_eq!(std::fs::read_to_string(target.join(file)).unwrap(), data);
        }
        for file in excluded {
            assert!(!target.join(file).exists());
        }
    }

    #[tokio::test]
    async fn a_pack_with_remote_files_needs_the_catalog_before_installation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pack.zip");
        let target = dir.path().join("game");
        let pack = manifest("quilt-0.27.1");
        let result = prepare(&Client::new(), None, &path, &pack, &target, |_| {}).await;
        assert!(matches!(result, Err(Error::CurseForgeUnavailable)));
        assert!(!target.exists());
    }

    #[test]
    fn missing_required_files_still_have_one_manual_link() {
        let mut pack = manifest("quilt-0.27.1");
        pack.files.push(pack.files[0].clone());
        pack.files.push(ManifestFile {
            project_id: 3,
            file_id: 4,
            required: false,
        });
        let (downloads, manual) = resolve_files(&pack, vec![], vec![], Path::new("game")).unwrap();
        assert!(downloads.is_empty());
        assert_eq!(manual.len(), 1);
        assert_eq!(manual[0].url, "https://www.curseforge.com/projects/1");
    }

    #[test]
    fn manual_downloads_point_to_the_selected_version() {
        let pack = manifest("fabric-0.16.5");
        let project = serde_json::from_value(serde_json::json!({
            "id": 1, "name": "Example", "summary": "", "slug": "example",
            "downloadCount": 1, "links": {"websiteUrl": "https://www.curseforge.com/minecraft/mc-mods/example/"}
        })).unwrap();
        let mut file: curseforge::File = serde_json::from_value(serde_json::json!({
            "id": 2, "modId": 1, "fileName": "example.jar", "fileLength": 1
        }))
        .unwrap();
        let (_, manual) =
            resolve_files(&pack, vec![file.clone()], vec![project], Path::new("game")).unwrap();
        assert_eq!(manual[0].title, "Example");
        assert!(manual[0].url.ends_with("/example/files/2"));
        file.mod_id = 3;
        assert!(matches!(
            resolve_files(&pack, vec![file], vec![], Path::new("game")),
            Err(Error::InvalidPack(_))
        ));
    }

    #[test]
    fn reads_the_primary_loader() {
        let loader = manifest("fabric-0.16.5").loader().unwrap().unwrap();
        assert_eq!(loader.loader, Loader::Fabric);
        assert_eq!(loader.version, "0.16.5");
        assert!(manifest("quilt-0.27.1").loader().unwrap().is_some());
    }

    #[test]
    fn reads_forge_and_rejects_unknown_loaders() {
        let loader = manifest("forge-47.3.0").loader().unwrap().unwrap();
        assert_eq!(loader.loader, Loader::Forge);
        assert_eq!(loader.version, "47.3.0");
        assert!(matches!(
            manifest("liteloader-1.12.2").loader(),
            Err(Error::UnsupportedLoader(_))
        ));
    }
}
