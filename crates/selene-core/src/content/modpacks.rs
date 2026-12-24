//! Pack release selection, installation and migration of a player's own add-ons.
use std::collections::{HashMap, HashSet};

use jiff::Timestamp;
use serde::Serialize;

use super::{Content, ImportResult, Pack, ProjectRef, Source, curseforge_id};
use crate::download::{self, Download, Progress};
use crate::instance::{Instance, PackOrigin};
use crate::manifest::VersionManifest;
use crate::mods::{ContentKind, ModFile, RemoteFile, base_name};
use crate::{Error, Result, modrinth};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackVersion {
    id: String,
    name: String,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    published: Option<Timestamp>,
    release: bool,
}

/// The pack file of one version, with what it is needed to start an instance before the
/// file is downloaded.
pub struct PackDownload {
    download: Download,
    version: PackVersion,
}

impl PackDownload {
    pub fn game_version<'a>(&'a self, manifest: &VersionManifest) -> Result<&'a str> {
        self.version
            .game_versions
            .iter()
            .find(|version| manifest.get(version).is_some())
            .map(String::as_str)
            .ok_or(Error::NoCompatibleVersion)
    }
}

impl Content<'_> {
    pub async fn modpack_versions(
        &self,
        source: Source,
        project_id: &str,
    ) -> Result<Vec<PackVersion>> {
        Ok(self
            .pack_downloads(source, project_id)
            .await?
            .into_iter()
            .map(|pack| pack.version)
            .collect())
    }

    async fn pack_downloads(&self, source: Source, project_id: &str) -> Result<Vec<PackDownload>> {
        match source {
            Source::Modrinth => {
                let versions = modrinth::all_versions(self.client, project_id).await?;
                Ok(versions
                    .into_iter()
                    .filter_map(|version| {
                        let file = version.primary_file().filter(|file| {
                            std::path::Path::new(&file.filename)
                                .extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("mrpack"))
                        })?;
                        Some(PackDownload {
                            download: Download {
                                url: file.url.clone(),
                                path: "pack.mrpack".into(),
                                sha1: file.hashes.sha1.clone(),
                                size: file.size,
                            },
                            version: PackVersion {
                                release: version.version_type == "release",
                                id: version.id,
                                name: version.version_number,
                                game_versions: version.game_versions,
                                loaders: version.loaders,
                                published: version.date_published,
                            },
                        })
                    })
                    .collect())
            }
            Source::Curseforge => {
                let id = curseforge_id(project_id)?;
                let files = self.curseforge_api()?.pack_files(id).await?;
                Ok(files
                    .into_iter()
                    .filter_map(|file| {
                        let remote = file.remote_file()?;
                        let (game_versions, loaders) = file
                            .game_versions
                            .into_iter()
                            .partition(|name| name.starts_with(|ch: char| ch.is_ascii_digit()));
                        Some(PackDownload {
                            download: Download {
                                url: remote.url,
                                path: "pack.zip".into(),
                                sha1: remote.sha1,
                                size: remote.size,
                            },
                            version: PackVersion {
                                id: file.id.to_string(),
                                name: if file.display_name.is_empty() {
                                    file.file_name
                                } else {
                                    file.display_name
                                },
                                game_versions,
                                loaders,
                                published: file
                                    .file_date
                                    .as_deref()
                                    .and_then(|date| date.parse().ok()),
                                release: file.release_type == 1,
                            },
                        })
                    })
                    .collect())
            }
        }
    }

    pub async fn pack_download(
        &self,
        source: Source,
        project_id: &str,
        version_id: Option<&str>,
    ) -> Result<PackDownload> {
        let mut packs = self.pack_downloads(source, project_id).await?;
        let index = match version_id {
            Some(id) => packs.iter().position(|pack| pack.version.id == id),
            None => packs
                .iter()
                .position(|pack| pack.version.release)
                .or((!packs.is_empty()).then_some(0)),
        }
        .ok_or(Error::NoCompatibleVersion)?;
        Ok(packs.swap_remove(index))
    }

    /// Persist the exact download before the instance is visible to background preparation.
    pub async fn create_pack_instance(
        &self,
        title: &str,
        game_version: &str,
        project: ProjectRef,
        pack: &PackDownload,
    ) -> Result<Instance> {
        let origin = PackOrigin {
            source: project.source,
            project_id: project.id,
            version_id: pack.version.id.clone(),
            version_name: pack.version.name.clone(),
            addons: Vec::new(),
            installing: Some(pack.version.id.clone()),
        };
        self.instances
            .create_with_pack(title, game_version, None, Some(origin))
            .await
    }

    pub async fn update_pack(
        &self,
        id: &str,
        created_at: Timestamp,
        version_id: Option<&str>,
        report: impl Fn(Progress) + Sync,
    ) -> Result<ImportResult> {
        let instance = self.instances.require_created(id, created_at).await?;
        let origin = instance.pack.as_ref().ok_or(Error::NoCompatibleVersion)?;
        let pending = origin.installing.as_deref();
        if pending.is_some() && version_id.is_some() && pending != version_id {
            return Err(Error::PackIncomplete);
        }
        let pack = self
            .pack_download(origin.source, &origin.project_id, pending.or(version_id))
            .await?;
        self.install_pack(instance, pack, report).await
    }

    async fn begin_pack_update(&self, instance: &Instance, target: &str) -> Result<()> {
        self.instances
            .edit(&instance.id, |current| {
                if current.created_at != instance.created_at || current.pack != instance.pack {
                    return Err(Error::ContentChanged);
                }
                let pending = current.pack.as_mut().ok_or(Error::NoCompatibleVersion)?;
                pending.installing = Some(target.to_owned());
                Ok(())
            })
            .await?;
        Ok(())
    }

    /// Keep the old version recorded until the files have arrived. An interrupted update
    /// resumes on the next launch using the separate installing marker.
    pub async fn install_pack(
        &self,
        instance: Instance,
        pack: PackDownload,
        report: impl Fn(Progress) + Sync,
    ) -> Result<ImportResult> {
        let origin = instance.pack.as_ref().ok_or(Error::NoCompatibleVersion)?;
        if origin
            .installing
            .as_ref()
            .is_some_and(|id| id != &pack.version.id)
        {
            return Err(Error::PackIncomplete);
        }
        let updating = origin.installing.is_none()
            || origin.version_id != pack.version.id
            || !origin.addons.is_empty();
        let old_loader = instance.loader.as_ref().map(|loader| loader.loader);
        self.instances
            .require_created(&instance.id, instance.created_at)
            .await?;

        // Isolate concurrent downloads and remove the archive even on parse errors or cancellation.
        tokio::fs::create_dir_all(&self.dirs.root)
            .await
            .map_err(|err| Error::io(&self.dirs.root, err))?;
        let temp = tempfile::Builder::new()
            .prefix(".modpack-")
            .tempdir_in(&self.dirs.root)
            .map_err(|err| Error::io(&self.dirs.root, err))?;
        let mut file = pack.download;
        file.path = temp.path().join(&file.path);
        let path = file.path.clone();
        download::download_all(self.client, vec![file], 1, |_| {}).await?;
        let read = Pack::read(&path).await?;
        let version = read.game_version()?;
        let loader = read.loader()?;
        let migrate = updating
            && (instance.version != version
                || old_loader != loader.as_ref().map(|build| build.loader));
        if !updating {
            self.instances
                .edit(&instance.id, |current| {
                    pending_pack(current, &instance, &pack.version.id)?;
                    version.clone_into(&mut current.version);
                    current.loader.clone_from(&loader);
                    Ok(())
                })
                .await?;
        }

        let game_dir = self.instances.game_dir(&instance.id);
        let (files, manual) = read.prepare(self, &path, &game_dir, &report).await?;
        if origin.installing.is_none() {
            self.begin_pack_update(&instance, &pack.version.id).await?;
        }
        let previous = updating.then(|| origin.addons.clone());
        let addons = files.addons.clone();
        let instance = self
            .instances
            .edit_and_save(
                &instance.id,
                |current| {
                    let origin = pending_pack(current, &instance, &pack.version.id)?;
                    origin.version_id = pack.version.id;
                    origin.version_name = pack.version.name;
                    origin.addons = addons;
                    origin.installing = None;
                    version.clone_into(&mut current.version);
                    current.loader = loader;
                    Ok(true)
                },
                move |config, bytes| {
                    files.commit(&game_dir, previous.as_deref(), || {
                        crate::fs::write_atomic_blocking(config, bytes)
                    })
                },
            )
            .await?;
        // A failure migrating player additions must not undo the already installed pack.
        let mods_left_behind = if migrate && let Some(pack) = &instance.pack {
            self.move_mods(
                &instance.id,
                &instance.version,
                instance.loader.as_ref(),
                &pack.addons,
                report,
            )
            .await
            .inspect_err(|err| log::warn!("could not move the player's mods along: {err}"))
            .is_err()
        } else {
            false
        };
        Ok(ImportResult {
            instance,
            manual,
            mods_left_behind,
        })
    }

    /// Keeps the pack's list of its add-ons right when the player updates one of them, so the next
    /// pack update replaces that file instead of leaving it next to the pack's own copy. Only for
    /// files in the instance's own folders, which is where a pack puts its add-ons.
    pub(super) async fn follow_renames(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
        swaps: &[(ModFile, RemoteFile)],
    ) -> Result<()> {
        if world.is_some() || swaps.is_empty() {
            return Ok(());
        }
        self.instances
            .edit_if_changed(instance_id, |instance| {
                let Some(pack) = instance.pack.as_mut() else {
                    return Ok(false);
                };
                let folder = kind.folder();
                let replacements = swaps
                    .iter()
                    .map(|(old, new)| {
                        (
                            format!("{folder}/{}", base_name(&old.file_name)),
                            format!("{folder}/{}", new.file_name),
                        )
                    })
                    .collect();
                Ok(rename_addons(&mut pack.addons, &replacements))
            })
            .await?;
        Ok(())
    }
}

// Resolve names against the original list. A -> B and B -> A must remain a swap.
fn rename_addons(addons: &mut Vec<String>, replacements: &HashMap<String, String>) -> bool {
    let mut changed = false;
    for name in addons.iter_mut() {
        if let Some(new) = replacements.get(name)
            && new != name
        {
            name.clone_from(new);
            changed = true;
        }
    }
    if changed {
        let mut seen = HashSet::with_capacity(addons.len());
        addons.retain(|name| seen.insert(name.clone()));
    }
    changed
}

fn pending_pack<'a>(
    current: &'a mut Instance,
    started: &Instance,
    target: &str,
) -> Result<&'a mut PackOrigin> {
    let origin = current.pack.as_mut().ok_or(Error::NoCompatibleVersion)?;
    let expected = started.pack.as_ref().ok_or(Error::NoCompatibleVersion)?;
    if current.created_at != started.created_at
        || origin.source != expected.source
        || origin.project_id != expected.project_id
        || origin.version_id != expected.version_id
        || origin.installing.as_deref() != Some(target)
    {
        return Err(Error::PackIncomplete);
    }
    Ok(origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::tests::Profile;
    use std::io::{Cursor, Write};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn pack_paths_follow_swaps_once_and_merge_duplicates() {
        let mut files = ["mods/a.jar", "mods/b.jar", "mods/c.jar", "shaders/a.zip"]
            .map(String::from)
            .to_vec();
        let rename = HashMap::from([
            ("mods/a.jar".to_owned(), "mods/b.jar".to_owned()),
            ("mods/b.jar".to_owned(), "mods/a.jar".to_owned()),
            ("mods/c.jar".to_owned(), "mods/b.jar".to_owned()),
        ]);
        assert!(rename_addons(&mut files, &rename));
        assert_eq!(files, ["mods/b.jar", "mods/a.jar", "shaders/a.zip"]);
        assert!(!rename_addons(&mut files, &HashMap::new()));
    }

    fn test_archive() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("modrinth.index.json", options).unwrap();
        zip.write_all(br#"{"formatVersion":1,"game":"minecraft","versionId":"v1","name":"Test","files":[],"dependencies":{"minecraft":"1.21.4"}}"#).unwrap();
        zip.start_file("overrides/config/test.txt", options)
            .unwrap();
        zip.write_all(b"installed").unwrap();
        zip.finish().unwrap().into_inner()
    }

    async fn serve_pack(bytes: Vec<u8>) -> PackDownload {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let download = Download {
            url: format!("http://{}/test.mrpack", listener.local_addr().unwrap()),
            path: "test.mrpack".into(),
            sha1: download::sha1_bytes(&bytes),
            size: bytes.len() as u64,
        };
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            assert!(socket.read(&mut [0; 1024]).await.unwrap() > 0);
            let header = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", bytes.len());
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&bytes).await.unwrap();
        });
        PackDownload {
            download,
            version: PackVersion {
                id: "v1".into(),
                name: "First".into(),
                game_versions: vec!["1.21.4".into()],
                loaders: Vec::new(),
                published: None,
                release: true,
            },
        }
    }

    #[tokio::test]
    async fn a_broken_update_keeps_the_installed_version_playable_and_retryable() {
        let profile = Profile::new();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let content = Content {
            client: &client,
            ..profile.content()
        };
        let project = ProjectRef {
            source: Source::Modrinth,
            id: "project".into(),
        };
        let first = serve_pack(test_archive()).await;
        let created = content
            .create_pack_instance("Test", "1.21.4", project, &first)
            .await
            .unwrap();
        let ready = content
            .install_pack(created, first, |_| {})
            .await
            .unwrap()
            .instance;
        let config = profile
            .instances
            .game_dir(&ready.id)
            .join("config/test.txt");
        std::fs::write(&config, "custom").unwrap();

        let mut bad = serve_pack(b"damaged".to_vec()).await;
        bad.version.id = "v2".into();
        assert!(
            content
                .install_pack(ready.clone(), bad, |_| {})
                .await
                .is_err()
        );
        let saved = profile.instances.require(&ready.id).await.unwrap();
        saved.ensure_pack_ready().unwrap();
        assert_eq!(saved, ready);
        assert_eq!(std::fs::read(&config).unwrap(), b"custom");

        let mut next = serve_pack(test_archive()).await;
        next.version.id = "v2".into();
        let success = content.install_pack(saved, next, |_| {}).await.unwrap();
        success.instance.ensure_pack_ready().unwrap();
        assert_eq!(success.instance.pack.unwrap().version_id, "v2");
        assert_eq!(std::fs::read(config).unwrap(), b"installed");
    }

    #[tokio::test]
    async fn a_broken_pack_resumes_in_place_and_only_unlocks_after_success() {
        let profile = Profile::new();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let content = Content {
            client: &client,
            ..profile.content()
        };
        let project = ProjectRef {
            source: Source::Modrinth,
            id: "project".into(),
        };
        let broken = serve_pack(b"not a zip".to_vec()).await;
        let instance = content
            .create_pack_instance("Test", "1.21.4", project, &broken)
            .await
            .unwrap();
        let id = instance.id.clone();
        let game = profile.instances.game_dir(&id);
        let world = game.join("saves/test/level.dat");
        tokio::fs::create_dir_all(world.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&world, b"saved world").await.unwrap();

        assert!(
            content
                .install_pack(instance, broken, |_| {})
                .await
                .is_err()
        );
        let saved = profile.instances.require(&id).await.unwrap();
        assert_eq!(
            saved.pack.as_ref().unwrap().installing.as_deref(),
            Some("v1")
        );
        assert!(matches!(
            saved.ensure_pack_ready(),
            Err(Error::PackIncomplete)
        ));

        let valid = serve_pack(test_archive()).await;
        profile
            .instances
            .update_card(&id, saved.created_at, "Renamed", None, None, None)
            .await
            .unwrap();
        content.install_pack(saved, valid, |_| {}).await.unwrap();
        assert_eq!(profile.instances.list().await.unwrap().len(), 1);
        let ready = profile.instances.require(&id).await.unwrap();
        ready.ensure_pack_ready().unwrap();
        assert_eq!(ready.name, "Renamed");
        assert_eq!(ready.pack.unwrap().version_id, "v1");
        assert_eq!(tokio::fs::read(world).await.unwrap(), b"saved world");
        assert_eq!(
            tokio::fs::read(game.join("config/test.txt")).await.unwrap(),
            b"installed"
        );
    }
}
