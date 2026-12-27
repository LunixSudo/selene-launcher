use super::*;
use crate::instance::PackOrigin;
use crate::loader::LoaderVersion;
use crate::mods::RemoteFile;
use serde_json::json;

pub(super) struct Profile {
    root: tempfile::TempDir,
    pub(super) instances: Instances,
    dirs: GameDirs,
    client: Client,
    cache: ContentCache,
}

impl Profile {
    pub(super) fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        Self {
            instances: Instances::new(root.path().join("instances")),
            dirs: GameDirs::new(root.path().join("game")),
            root,
            client: Client::new(),
            cache: ContentCache::default(),
        }
    }

    pub(super) fn content(&self) -> Content<'_> {
        Content {
            client: &self.client,
            instances: &self.instances,
            dirs: &self.dirs,
            curseforge: None,
            cache: &self.cache,
        }
    }
}

#[test]
fn manual_files_open_their_own_catalog_and_keep_the_target_folder() {
    let file = ManualDownload::unlinked("resourcepacks/Ice & Wood.zip");
    assert_eq!(file.folder.as_deref(), Some("resourcepacks"));
    assert_eq!(file.title, "Ice & Wood.zip");
    assert_eq!(
        file.url,
        "https://modrinth.com/resourcepacks?q=Ice+%26+Wood"
    );
    let file = ManualDownload::unlinked("shaderpacks/Water.zip");
    assert_eq!(file.url, "https://modrinth.com/shaders?q=Water");
}

#[tokio::test]
async fn a_data_pack_requires_a_selected_world_inside_an_existing_instance() {
    let profile = Profile::new();
    let content = profile.content();
    let instance = profile
        .instances
        .create("Test", "1.21.4", None)
        .await
        .unwrap();
    let game = profile.instances.game_dir(&instance.id);
    std::fs::create_dir_all(game.join("saves/world")).unwrap();
    let resolve = |world| content.content_dir(&instance.id, ContentKind::DataPack, world);
    assert!(matches!(resolve(None), Err(Error::NoWorld)));
    assert!(resolve(Some("../other")).is_err());
    assert_eq!(resolve(Some("world")).unwrap(), game.join("saves/world"));
    assert_eq!(
        content
            .content_dir(&instance.id, ContentKind::Mod, Some("world"))
            .unwrap(),
        game
    );
    assert!(matches!(
        content.content_dir("../bad", ContentKind::Mod, None),
        Err(Error::UnknownInstance(_))
    ));
}

#[tokio::test]
async fn local_import_checks_catalog_access_before_creating_an_instance() {
    use std::io::Write;
    let profile = Profile::new();
    let path = profile.root.path().join("pack.zip");
    let content = profile.content();
    for required in [true, false] {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        let index = json!({
            "manifestType":"minecraftModpack","manifestVersion":1,"name":"Archive",
            "minecraft":{"version":"1.21.4"},
            "files":[{"fileID":2,"projectID":1,"required":required}],
        });
        zip.write_all(index.to_string().as_bytes()).unwrap();
        zip.finish().unwrap();
        let pack = content.read_import(&path).await;
        if required {
            assert!(matches!(pack, Err(Error::CurseForgeUnavailable)));
        } else {
            assert!(matches!(pack, Ok(Pack::Curseforge(_))));
        }
    }
}

#[tokio::test]
async fn installed_projects_only_needs_the_requested_catalog() {
    let profile = Profile::new();
    let content = profile.content();
    let instance = profile
        .instances
        .create("Test", "1.21.4", None)
        .await
        .unwrap();
    let list =
        |source| content.installed_projects(&instance.id, ContentKind::ResourcePack, None, source);
    assert!(list(None).await.unwrap().is_empty());
    assert!(list(Some(Source::Modrinth)).await.unwrap().is_empty());
    assert!(matches!(
        list(Some(Source::Curseforge)).await,
        Err(Error::CurseForgeUnavailable)
    ));
}

#[tokio::test]
async fn only_the_summary_can_reuse_a_scan_before_the_folder_changes() {
    let profile = Profile::new();
    let content = profile.content();
    let instance = profile
        .instances
        .create("Test", "1.21.4", None)
        .await
        .unwrap();
    let id = &instance.id;
    let kind = ContentKind::ResourcePack;
    let game = profile.instances.game_dir(id);
    std::fs::create_dir_all(&game).unwrap();
    let files = content
        .preview_installed_content(id, kind, None, |_| {})
        .await
        .unwrap();
    assert!(files.is_empty());
    let hashes: Vec<_> = files.into_iter().map(|file| file.file.sha1).collect();
    // The path becomes unreadable after the list appears and before the user clicks Update.
    let dir = kind.dir(&game);
    if dir.exists() {
        std::fs::remove_dir(&dir).unwrap();
    }
    std::fs::write(&dir, "not a directory").unwrap();
    let count = |hashes| content.count_content_updates(id, kind, hashes, None::<fn(_)>);
    assert_eq!(count(Some(&hashes)).await.unwrap(), Some(0));
    let unknown = [String::from("missing-from-version-cache")];
    assert_eq!(count(Some(&unknown)).await.unwrap(), None);
    assert!(matches!(count(None).await, Err(Error::Io { .. })));
    assert!(matches!(
        content.update_all(id, kind, None, |_| {}).await,
        Err(Error::Io { .. })
    ));
    assert_eq!(std::fs::read_to_string(dir).unwrap(), "not a directory");
}

#[tokio::test]
async fn summary_previews_empty_folders_but_does_not_read_an_open_folder_again() {
    let profile = Profile::new();
    let instance = profile
        .instances
        .create("Test", "1.21.4", None)
        .await
        .unwrap();
    let content = profile.content();
    let kind = ContentKind::ResourcePack;
    let mut preview = None;
    let count = content
        .count_content_updates(&instance.id, kind, None, Some(|rows| preview = Some(rows)))
        .await
        .unwrap();
    assert_eq!(count, Some(0));
    assert!(preview.unwrap().is_empty());
    content
        .count_content_updates(
            &instance.id,
            kind,
            Some(&[]),
            Some(|_| panic!("duplicate scan")),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_disappearing_file_is_not_an_empty_curseforge_match() {
    let profile = Profile::new();
    let content = profile.content();
    let client = CurseForge::new(profile.client.clone(), None).unwrap();
    let root = profile.root.path();
    let kind = ContentKind::ResourcePack;
    let path = kind.dir(root).join("pack.zip");
    std::fs::create_dir_all(kind.dir(root)).unwrap();
    std::fs::write(&path, "fixture").unwrap();
    let files = crate::mods::list(root, kind).await.unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(matches!(
        content
            .curseforge_matches(&client, root, kind, &files)
            .await,
        Err(Error::Io { .. })
    ));
}

#[tokio::test]
async fn preview_rejects_missing_loader_and_malformed_curseforge_id_before_network_access() {
    let profile = Profile::new();
    let content = profile.content();
    let instance = profile
        .instances
        .create("Test", "1.21.4", None)
        .await
        .unwrap();
    let request = |kind| InstallRequest {
        instance_id: instance.id.clone(),
        kind,
        world: None,
        items: vec![ProjectRef {
            source: Source::Curseforge,
            id: "invalid".into(),
        }],
    };
    assert!(matches!(
        content.preview_install(request(ContentKind::Mod)).await,
        Err(Error::NoLoader)
    ));
    assert!(matches!(
        content
            .preview_install(request(ContentKind::ResourcePack))
            .await,
        Err(Error::NoCompatibleVersion)
    ));
}

#[tokio::test]
async fn a_loader_change_is_saved_without_touching_other_instance_settings() {
    let profile = Profile::new();
    let content = profile.content();
    let mut instance = profile
        .instances
        .create("Test", "1.21.4", None)
        .await
        .unwrap();
    assert!(matches!(
        content
            .change_loader_build(&instance.id, instance.created_at, "1".into())
            .await,
        Err(Error::NoCompatibleVersion)
    ));
    instance.loader = Some(LoaderVersion {
        loader: Loader::Fabric,
        version: "1".into(),
    });
    profile
        .instances
        .edit(&instance.id, |current| {
            current.loader.clone_from(&instance.loader);
            Ok(())
        })
        .await
        .unwrap();
    let updated = content
        .change_loader_build(&instance.id, instance.created_at, "2".into())
        .await
        .unwrap();
    instance.loader.as_mut().unwrap().version = "2".into();
    assert_eq!(instance, updated);
    assert_eq!(
        profile.instances.require(&instance.id).await.unwrap(),
        updated
    );
}

#[tokio::test]
async fn an_interrupted_update_keeps_its_target_and_blocks_a_different_release() {
    let profile = Profile::new();
    let content = profile.content();
    let mut instance = profile
        .instances
        .create("Test", "1.21.4", None)
        .await
        .unwrap();
    instance.pack = Some(PackOrigin {
        source: Source::Modrinth,
        project_id: "project".into(),
        version_id: "v1".into(),
        version_name: "Release".into(),
        addons: vec!["mods/own.jar".into()],
        installing: Some("v2".into()),
    });
    profile
        .instances
        .edit(&instance.id, |current| {
            current.pack.clone_from(&instance.pack);
            Ok(())
        })
        .await
        .unwrap();
    assert!(matches!(
        instance.ensure_pack_ready(),
        Err(Error::PackIncomplete)
    ));
    assert!(matches!(
        content
            .update_pack(&instance.id, instance.created_at, Some("v3"), |_| {})
            .await,
        Err(Error::PackIncomplete)
    ));
    assert!(matches!(
        content
            .change_version(
                &instance.id,
                instance.created_at,
                "1.21.5".into(),
                None,
                |_| {}
            )
            .await,
        Err(Error::PackIncomplete)
    ));
    assert!(matches!(
        content
            .change_loader_build(&instance.id, instance.created_at, "2".into())
            .await,
        Err(Error::PackIncomplete)
    ));
    let path = profile.root.path().join("incomplete.mrpack");
    assert!(matches!(
        content
            .export_pack(
                &instance.id,
                instance.created_at,
                &path,
                vec![],
                PackFormat::Mrpack
            )
            .await,
        Err(Error::PackIncomplete)
    ));
    assert!(!path.exists());
    assert_eq!(
        profile.instances.require(&instance.id).await.unwrap(),
        instance
    );
}

#[tokio::test]
async fn export_does_not_read_a_replacement_instance() {
    let profile = Profile::new();
    let instance = profile
        .instances
        .create("Test", "1.21.4", None)
        .await
        .unwrap();
    let path = profile.root.path().join("pack.mrpack");
    std::fs::write(&path, "original").unwrap();
    let result = profile
        .content()
        .export_pack(
            &instance.id,
            jiff::Timestamp::UNIX_EPOCH,
            &path,
            vec![],
            PackFormat::Mrpack,
        )
        .await;
    assert!(matches!(result, Err(Error::UnknownInstance(_))));
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
}

#[tokio::test]
async fn mixed_install_validates_all_destinations_before_downloading() {
    let profile = Profile::new();
    let file = |name: &str| RemoteFile {
        file_name: name.into(),
        url: "unused".into(),
        size: 3,
        sha1: "unused".into(),
    };
    let files = [
        (ContentKind::Mod, file("dep.jar")),
        (ContentKind::DataPack, file("data.zip")),
    ];
    let result = crate::mods::install_batch(
        &profile.client,
        &profile.dirs.root,
        None,
        &files,
        None,
        |_| panic!("unexpected download"),
    )
    .await;
    assert!(matches!(result, Err(Error::NoWorld)));
    assert!(!profile.dirs.root.exists());
}

#[test]
fn project_keys_match_the_frontend_contract() {
    let value = json!({"source": "curseforge", "id": "42"});
    let project: ProjectRef = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(project.source, Source::Curseforge);
    assert_eq!(serde_json::to_value(project).unwrap(), value);
}

#[tokio::test]
async fn a_pack_sees_an_enabled_mod_without_mixing_the_two_file_lists() {
    let profile = Profile::new();
    let content = profile.content();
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
    let game = profile.instances.game_dir(&instance.id);
    let mut verified = Vec::new();
    for (name, project, loader, deps) in [
        ("mods/performance.jar", "performance", "fabric", json!([])),
        (
            "resourcepacks/strings.zip",
            "translation",
            "minecraft",
            json!([{"project_id":"performance","dependency_type":"required"}]),
        ),
    ] {
        let path = game.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let data = format!("fixture-{name}");
        std::fs::write(&path, &data).unwrap();
        let sha1 = crate::download::sha1_bytes(data.as_bytes());
        verified.push(
            serde_json::from_value(json!({
                "id": format!("{project}-one"), "project_id":project, "name":project,
                "version_number":"1","version_type":"release","loaders":[loader],
                "game_versions":["1.21.4"],"dependencies":deps,
                "files":[{"url":"https://cdn.modrinth.com/test", "filename":name, "primary":true,
                    "size":data.len(), "hashes":{"sha1":sha1}}]
            }))
            .unwrap(),
        );
    }
    crate::modrinth::remember_installed(verified);
    for kind in [ContentKind::Mod, ContentKind::ResourcePack] {
        let items = content
            .preview_installed_content(&instance.id, kind, None, |_| {})
            .await
            .unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].issues.is_empty());
        assert_eq!(items[0].fits_version, Some(true));
    }
    let already = InstallRequest {
        instance_id: instance.id.clone(),
        kind: ContentKind::ResourcePack,
        world: None,
        items: vec![ProjectRef {
            source: Source::Modrinth,
            id: "performance".into(),
        }],
    };
    let result = content
        .install_content(&already, None, |_| panic!("unexpected download"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.installed, 0);
}
