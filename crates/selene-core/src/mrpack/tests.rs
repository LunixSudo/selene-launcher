use super::*;
use std::io::Write;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

async fn extract_overrides(pack: &Path, game_dir: &Path, folders: &[&str]) -> Result<()> {
    let client = Client::builder().no_proxy().build().unwrap();
    let files = files::prepare(&client, pack, game_dir, folders, Vec::new(), |_| {}).await?;
    files.install(game_dir).await
}

fn update_addons(game: &Path, old: &[String], new: &[String]) -> Result<()> {
    let mut pack = files::Prepared::empty(game)?;
    pack.addons = new.to_vec();
    pack.commit(game, Some(old), || Ok(()))
}

fn archive(pack: &Path, entries: &[(&str, &[u8])]) {
    let mut zip = ZipWriter::new(File::create(pack).unwrap());
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for &(name, data) in entries {
        zip.start_file(name, stored).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[tokio::test]
async fn the_index_identifies_a_renamed_modpack() {
    use crate::content::Pack;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("renamed.zip");
    let mr = br#"{"formatVersion":1,"game":"minecraft","versionId":"v1","name":"Example","files":[],"dependencies":{"minecraft":"1.21.4"}}"#;
    let cf = br#"{"manifestVersion":1,"manifestType":"minecraftModpack","minecraft":{"version":"1.21.4"},"name":"Example"}"#;
    archive(&path, &[(INDEX_FILE, mr)]);
    assert!(matches!(Pack::read(&path).await, Ok(Pack::Modrinth(_))));
    let path = dir.path().join("renamed.mrpack");
    archive(&path, &[("manifest.json", cf)]);
    assert!(matches!(Pack::read(&path).await, Ok(Pack::Curseforge(_))));
    archive(&path, &[("unrelated.json", cf)]);
    assert!(matches!(
        Pack::read(&path).await,
        Err(Error::InvalidPack(_))
    ));
}

#[tokio::test]
async fn an_update_cannot_merge_bundled_maps_into_player_worlds() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    let world = game.join("saves/Island");
    std::fs::create_dir_all(&world).unwrap();
    std::fs::write(world.join("level.dat"), "progress").unwrap();
    std::fs::write(game.join("servers.dat"), "favourites").unwrap();
    let pack = root.path().join("maps.mrpack");
    archive(
        &pack,
        &[
            ("overrides/saves/Island/level.dat", b"start"),
            ("overrides/saves/Island/region/r.0.0.mca", b"old chunks"),
            ("overrides/saves/Dunes/level.dat", b"new map"),
            ("overrides/servers.dat", b"default"),
        ],
    );
    extract_overrides(&pack, &game, &[OVERRIDES]).await.unwrap();
    assert_eq!(std::fs::read(world.join("level.dat")).unwrap(), b"progress");
    assert!(!world.join("region").exists());
    assert_eq!(
        std::fs::read(game.join("servers.dat")).unwrap(),
        b"favourites"
    );
    assert_eq!(
        std::fs::read(game.join("saves/Dunes/level.dat")).unwrap(),
        b"new map"
    );
}

#[tokio::test]
async fn a_failed_config_write_restores_updated_removed_and_disabled_files() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    let mods = game.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    let old = ["mods/a.jar", "mods/b.jar", "mods/c.jar"].map(String::from);
    std::fs::write(mods.join("a.jar"), "old a").unwrap();
    std::fs::write(mods.join("b.jar.disabled"), "old b").unwrap();
    std::fs::write(mods.join("c.jar"), "old c").unwrap();
    let pack = root.path().join("new.mrpack");
    archive(
        &pack,
        &[
            ("overrides/mods/a.jar", b"new a"),
            ("overrides/mods/b.jar", b"new b"),
            ("overrides/mods/d.jar", b"new d"),
        ],
    );
    let client = Client::builder().no_proxy().build().unwrap();
    let batch = files::prepare(&client, &pack, &game, &[OVERRIDES], vec![], |_| {})
        .await
        .unwrap();
    let result = batch.commit(&game, Some(&old), || {
        assert_eq!(std::fs::read(mods.join("a.jar")).unwrap(), b"new a");
        assert_eq!(
            std::fs::read(mods.join("b.jar.disabled")).unwrap(),
            b"new b"
        );
        assert!(!mods.join("b.jar").exists());
        assert!(!mods.join("c.jar").exists());
        assert_eq!(std::fs::read(mods.join("d.jar")).unwrap(), b"new d");
        Err(Error::io(
            "instance.json",
            std::io::ErrorKind::StorageFull.into(),
        ))
    });
    assert!(matches!(result, Err(Error::Io { .. })));
    assert_eq!(std::fs::read(mods.join("a.jar")).unwrap(), b"old a");
    assert_eq!(
        std::fs::read(mods.join("b.jar.disabled")).unwrap(),
        b"old b"
    );
    assert_eq!(std::fs::read(mods.join("c.jar")).unwrap(), b"old c");
    assert_eq!(mods.read_dir().unwrap().count(), 3);
    assert_eq!(game.read_dir().unwrap().count(), 1);
}

#[tokio::test]
async fn a_missing_download_never_publishes_files_from_the_archive() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    std::fs::create_dir_all(game.join("mods")).unwrap();
    let local = game.join("options.txt");
    std::fs::write(&local, "player settings").unwrap();
    let pack = root.path().join("new.mrpack");
    archive(&pack, &[("overrides/options.txt", b"pack settings")]);
    let origin = crate::test_http::serve(&[("/a", b"new")]).await;
    let files = ["a", "b"]
        .into_iter()
        .map(|name| Download {
            path: game.join(format!("mods/{name}.jar")),
            url: format!("{origin}/{name}"),
            sha1: crate::download::sha1_bytes(b"new"),
            size: 3,
        })
        .collect();
    let client = Client::builder().no_proxy().build().unwrap();
    assert!(
        files::prepare(&client, &pack, &game, &[OVERRIDES], files, |_| {})
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(local).unwrap(), b"player settings");
    assert_eq!(game.join("mods").read_dir().unwrap().count(), 0);
    assert_eq!(game.read_dir().unwrap().count(), 2);
}

#[tokio::test]
async fn damaged_override_leaves_every_original_file_in_place() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    let first = game.join("options.txt");
    std::fs::create_dir(&game).unwrap();
    std::fs::write(&first, "player settings").unwrap();
    let pack = root.path().join("pack.mrpack");
    let last = b"corrupted file";
    archive(
        &pack,
        &[
            ("overrides/options.txt", b"pack settings"),
            ("overrides/second.txt", b"new file"),
            ("overrides/last.txt", last),
        ],
    );
    let mut bytes = std::fs::read(&pack).unwrap();
    let offset = bytes
        .windows(last.len())
        .position(|part| part == last)
        .unwrap();
    bytes[offset] ^= 1;
    std::fs::write(&pack, bytes).unwrap();
    assert!(extract_overrides(&pack, &game, &[OVERRIDES]).await.is_err());
    assert_eq!(std::fs::read_to_string(first).unwrap(), "player settings");
    assert_eq!(std::fs::read_dir(&game).unwrap().count(), 1);
}

#[tokio::test]
async fn a_conflicting_directory_leaves_prior_overrides_intact() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    let first = game.join("options.txt");
    std::fs::create_dir_all(game.join("config")).unwrap();
    std::fs::write(&first, "original").unwrap();
    let pack = root.path().join("pack.zip");
    archive(
        &pack,
        &[("files/options.txt", b"updated"), ("files/config", b"file")],
    );
    assert!(extract_overrides(&pack, &game, &["files"]).await.is_err());
    assert_eq!(std::fs::read_to_string(first).unwrap(), "original");
    assert!(game.join("config").is_dir());
}

#[tokio::test]
async fn client_overrides_take_precedence_in_either_archive_order() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    let pack = root.path().join("pack.mrpack");
    for reversed in [false, true] {
        let mut entries: [(&str, &[u8]); 2] = [
            ("overrides/options.txt", b"common"),
            ("client-overrides/options.txt", b"client"),
        ];
        if reversed {
            entries.reverse();
        }
        archive(&pack, &entries);
        extract_overrides(&pack, &game, &[OVERRIDES, CLIENT_OVERRIDES])
            .await
            .unwrap();
        assert_eq!(std::fs::read(game.join("options.txt")).unwrap(), b"client");
    }
}

#[test]
fn a_pack_can_ship_a_previously_enabled_file_disabled() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("mods")).unwrap();
    let disabled = root.path().join("mods/test.jar.disabled");
    std::fs::write(&disabled, "new").unwrap();
    update_addons(
        root.path(),
        &["mods/test.jar".into()],
        &["mods/test.jar.disabled".into()],
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(disabled).unwrap(), "new");
}

#[test]
fn rejects_paths_leaving_the_game_folder() {
    assert!(safe_relative_path("mods/sodium.jar").is_ok());
    assert!(safe_relative_path("../evil.jar").is_err());
    assert!(safe_relative_path("/etc/passwd").is_err());
    assert!(safe_relative_path("mods/../../evil").is_err());
    assert!(safe_relative_path("").is_err());
}

#[test]
fn only_allowed_hosts_are_linked() {
    assert!(is_allowed_host("https://cdn.modrinth.com/data/a/b.jar"));
    assert!(is_allowed_host("https://edge.forgecdn.net/files/1/2/a.jar"));
    assert!(!is_allowed_host("https://example.com/a.jar"));
    assert!(!is_allowed_host("http://cdn.modrinth.com/data/a/b.jar"));
}

#[test]
fn reads_loader_from_dependencies() {
    let mut index = PackIndex {
        format_version: 1,
        game: "minecraft".into(),
        version_id: "1".into(),
        name: "Pack".into(),
        summary: None,
        files: Vec::new(),
        dependencies: HashMap::from([
            ("minecraft".into(), "1.21.10".into()),
            ("fabric-loader".into(), "0.20.1".into()),
        ]),
    };

    assert_eq!(index.game_version().unwrap(), "1.21.10");
    assert_eq!(
        index.loader().unwrap(),
        Some(LoaderVersion {
            loader: Loader::Fabric,
            version: "0.20.1".into()
        })
    );

    index.dependencies.remove("fabric-loader");
    index
        .dependencies
        .insert("neoforge".into(), "21.10.64".into());
    assert_eq!(index.loader().unwrap().unwrap().loader, Loader::NeoForge);

    index.dependencies.remove("neoforge");
    index
        .dependencies
        .insert("liteloader".into(), "1.12.2".into());
    assert!(matches!(index.loader(), Err(Error::UnsupportedLoader(_))));
}

#[test]
fn switches_on_add_ons_new_to_the_pack() {
    let dir = tempfile::tempdir().unwrap();
    let mods = dir.path().join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for name in [
        "kept.jar",
        "kept.jar.disabled",
        "new.jar",
        "new.jar.disabled",
    ] {
        std::fs::write(mods.join(name), name).unwrap();
    }
    let old = ["mods/kept.jar".to_owned()];
    let new = ["mods/kept.jar".to_owned(), "mods/new.jar".to_owned()];
    update_addons(dir.path(), &old, &new).unwrap();
    assert!(!mods.join("kept.jar").exists());
    assert_eq!(
        std::fs::read_to_string(mods.join("kept.jar.disabled")).unwrap(),
        "kept.jar"
    );
    assert!(mods.join("new.jar").exists());
    assert!(!mods.join("new.jar.disabled").exists());
}

#[test]
fn a_pack_cannot_drop_player_data_outside_the_managed_folders() {
    let dir = tempfile::tempdir().unwrap();
    let options = dir.path().join("options.txt");
    std::fs::write(&options, "options").unwrap();
    update_addons(dir.path(), &["options.txt".to_owned()], &[]).unwrap();
    assert_eq!(std::fs::read_to_string(options).unwrap(), "options");
}

#[tokio::test]
async fn saving_over_an_archive_skips_its_old_contents_and_repeated_folders() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path();
    let config = game.join("config");
    std::fs::create_dir_all(config.join("sub")).unwrap();
    std::fs::write(config.join("sub/a.toml"), "key=true").unwrap();
    let out = config.join("existing.mrpack");
    std::fs::write(&out, "previous").unwrap();
    write_pack(
        &out,
        INDEX_FILE,
        b"{}".to_vec(),
        game,
        vec![],
        &["config".into(), "config/sub".into(), "config".into()],
    )
    .await
    .unwrap();
    let zip = open(&out).unwrap();
    assert_eq!(zip.len(), 2);
    assert!(zip.index_for_name("overrides/config/sub/a.toml").is_some());
    assert!(
        zip.index_for_name("overrides/config/existing.mrpack")
            .is_none()
    );
}

#[tokio::test]
async fn failed_export_keeps_the_existing_archive_and_no_staging_files() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("pack.mrpack");
    std::fs::write(&out, "previous").unwrap();
    let result = write_pack(
        &out,
        INDEX_FILE,
        b"{}".to_vec(),
        dir.path(),
        vec!["mods/gone.jar".into()],
        &[],
    )
    .await;
    assert!(result.is_err());
    assert_eq!(std::fs::read(&out).unwrap(), b"previous");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn packaged_resources_travel_without_recompression() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path();
    let out = game.join("pack.mrpack");
    std::fs::create_dir_all(game.join("resourcepacks")).unwrap();
    archive(
        &game.join("resourcepacks/Blue.ZIP"),
        &[("pack.mcmeta", b"{}")],
    );
    write_pack(
        &out,
        INDEX_FILE,
        b"{}".to_vec(),
        game,
        vec![],
        &["resourcepacks".into()],
    )
    .await
    .unwrap();
    let mut zip = open(&out).unwrap();
    assert_eq!(
        zip.by_name("overrides/resourcepacks/Blue.ZIP")
            .unwrap()
            .compression(),
        zip::CompressionMethod::Stored
    );
    assert_eq!(
        zip.by_name(INDEX_FILE).unwrap().compression(),
        zip::CompressionMethod::Deflated
    );
}

#[tokio::test]
async fn round_trips_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path().join("game");
    std::fs::create_dir_all(game.join("config/sub")).unwrap();
    std::fs::write(game.join("config/sub/a.toml"), b"x = 1").unwrap();
    let index = PackIndex {
        format_version: 1,
        game: "minecraft".into(),
        version_id: "1".into(),
        name: "Pack".into(),
        summary: None,
        files: Vec::new(),
        dependencies: HashMap::from([("minecraft".into(), "1.21.10".into())]),
    };
    let pack = dir.path().join("pack.mrpack");
    let bytes = serde_json::to_vec(&index).unwrap();
    write_pack(
        &pack,
        INDEX_FILE,
        bytes,
        &game,
        Vec::new(),
        &["config".into()],
    )
    .await
    .unwrap();

    let read = crate::content::Pack::read(&pack).await.unwrap();
    assert_eq!(read.name(), "Pack");
    let target = dir.path().join("imported");
    extract_overrides(&pack, &target, &[OVERRIDES, CLIENT_OVERRIDES])
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(target.join("config/sub/a.toml")).unwrap(),
        "x = 1"
    );
}
