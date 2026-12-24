use super::*;

pub(in crate::server) fn fixture(root: &Path) -> (Server, PathBuf) {
    let id = "server-0123456789abcdef";
    let dir = root.join(id);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("server.properties"), "level-name=world\n").unwrap();
    fs::write(dir.join("server.jar"), "installed engine").unwrap();
    let server = Server {
        id: id.into(),
        name: "Local".into(),
        version: "1.21".into(),
        engine: Engine::Paper,
        build: "1".into(),
        port: 25565,
        memory_mb: 1024,
        runtime: "java-runtime-delta".into(),
    };
    (server, dir)
}

#[test]
fn quick_open_only_indexes_visible_text_files() {
    let base = tempfile::tempdir().unwrap();
    let (_, dir) = fixture(base.path());
    for name in ["plugins/a", "plugins/b", "libraries", ".history"] {
        fs::create_dir_all(dir.join(name)).unwrap();
        fs::write(dir.join(name).join("config.yml"), b"").unwrap();
    }
    fs::write(dir.join("eula.txt"), b"").unwrap();
    fs::write(dir.join("plugins/mod.jar"), b"").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&dir, dir.join("plugins/back")).unwrap();
    let index = file_index(&dir).unwrap();
    assert!(!index.truncated);
    assert_eq!(
        index.paths,
        [
            "server.properties",
            "plugins/a/config.yml",
            "plugins/b/config.yml"
        ]
    );
}

#[test]
fn editor_preserves_external_changes_and_limits_the_scope() {
    let base = tempfile::tempdir().unwrap();
    let (_, dir) = fixture(base.path());
    let path = "src/main/Main.java";
    validate_new_file(&dir, path).unwrap();
    write_text(&dir, path, "first", None).unwrap();
    assert!(validate_new_file(&dir, path).is_err());
    assert!(files(&dir, "src/main").unwrap()[0].editable);
    for name in [
        "src/Main.rs",
        "web/view.svelte",
        "config/server.yml",
        "Makefile",
    ] {
        validate_new_file(&dir, name).unwrap();
    }
    assert!(write_text(&dir, path, "duplicate", None).is_err());
    write_text(&dir, path, "second", Some("first")).unwrap();
    assert!(write_text(&dir, path, "third", Some("first")).is_err());
    assert_eq!(read_text(&dir, path).unwrap(), "second");
    for name in [
        "../note.txt",
        "eula.txt",
        "selene-server.json",
        "server.jar",
        "aux.txt",
        "notes:extra.txt",
    ] {
        assert!(validate_new_file(&dir, name).is_err());
        assert!(write_text(&dir, name, "content", None).is_err());
    }
    assert!(
        files(&dir, "")
            .unwrap()
            .iter()
            .any(|e| e.name == "src" && e.directory)
    );
}

#[test]
fn backup_storage_must_be_available_before_replacing_a_server() {
    let base = tempfile::tempdir().unwrap();
    let (_, dir) = fixture(base.path());
    let next = tempfile::tempdir_in(base.path()).unwrap();
    fs::write(next.path().join("server.jar"), b"new server").unwrap();
    fs::write(base.path().join(".history"), b"unrelated file").unwrap();
    assert!(replace_project(&dir, &next).is_err());
    assert_eq!(
        fs::read(dir.join("server.jar")).unwrap(),
        b"installed engine"
    );
    assert_eq!(
        fs::read(base.path().join(".history")).unwrap(),
        b"unrelated file"
    );
}

#[test]
fn a_broken_backup_does_not_hide_healthy_ones() {
    let base = tempfile::tempdir().unwrap();
    let (server, dir) = fixture(base.path());
    let root = history(&dir).unwrap();
    let healthy = root.join("snapshot-good/server");
    fs::create_dir_all(&healthy).unwrap();
    fs::write(
        healthy.join("selene-server.json"),
        serde_json::to_vec(&server).unwrap(),
    )
    .unwrap();
    fs::write(healthy.join("server.jar"), b"backup").unwrap();
    fs::create_dir_all(root.join("snapshot-broken/server")).unwrap();
    let all = snapshots(&dir).unwrap();
    assert_eq!(all.len(), 2);
    assert!(snapshot_path(&dir, "snapshot-good").is_ok());
    assert!(snapshot_path(&dir, "snapshot-broken").is_err());
    assert!(restore_snapshot(&dir, &server, "snapshot-broken").is_err());
    assert_eq!(
        fs::read(dir.join("server.jar")).unwrap(),
        b"installed engine"
    );
}

#[test]
fn reads_escaped_world_names_and_ignores_continued_settings() {
    let base = tempfile::tempdir().unwrap();
    let (_, dir) = fixture(base.path());
    let properties = dir.join("server.properties");
    fs::write(
        &properties,
        "level-name=Spawn\nmotd=one\\\n level-name=Other\n",
    )
    .unwrap();
    assert_eq!(level_folder(&dir).unwrap(), "Spawn");
    fs::write(&properties, "level-name: \\u041C\\u0438\\u0440\\ 1\n").unwrap();
    assert_eq!(level_folder(&dir).unwrap(), "Мир 1");
    fs::write(&properties, "level-name \\uD83C\\uDF0D\n").unwrap();
    assert_eq!(level_folder(&dir).unwrap(), "🌍");
}

#[test]
fn world_resets_leave_unrelated_directories_alone() {
    let base = tempfile::tempdir().unwrap();
    let (_, dir) = fixture(base.path());
    fs::create_dir_all(dir.join("world")).unwrap();
    fs::write(dir.join("world/level.dat"), b"main world").unwrap();
    fs::create_dir_all(dir.join("world_nether")).unwrap();
    fs::write(dir.join("world_nether/settings.txt"), b"other").unwrap();
    assert!(reset_world(&dir, Engine::Paper, None).is_err());
    assert!(dir.join("world/level.dat").is_file());
    assert!(dir.join("world_nether/settings.txt").is_file());
    for name in ["config", "MODS", "plugins", "server.properties"] {
        fs::write(
            dir.join("server.properties"),
            format!("level-name={name}\n"),
        )
        .unwrap();
        assert!(level_folder(&dir).is_err());
    }
}

#[test]
fn server_exports_store_already_compressed_files() {
    let base = tempfile::tempdir().unwrap();
    let (server, dir) = fixture(base.path());
    fs::create_dir(dir.join("plugins")).unwrap();
    fs::write(dir.join("plugins/a.jar"), [1_u8; 1000]).unwrap();
    let path = base.path().join("server.zip");
    export_zip(&dir, &server, &path).unwrap();
    let mut zip = archive::open(&path).unwrap();
    assert_eq!(
        zip.by_name("plugins/a.jar").unwrap().compression(),
        zip::CompressionMethod::Stored
    );
}

#[test]
fn project_round_trip_keeps_runtime_and_the_previous_files() {
    let base = tempfile::tempdir().unwrap();
    let (mut server, dir) = fixture(base.path());
    let file = "plugins/test/config.yml";
    write_text(&dir, file, "first", None).unwrap();
    let pack = base.path().join("project.zip");
    export_zip(&dir, &server, &pack).unwrap();
    assert!(archive::open(&pack).unwrap().by_name("server.jar").is_err());
    write_text(&dir, file, "second", Some("first")).unwrap();
    server.engine = Engine::Vanilla;
    assert!(import_zip(&dir, &server, &pack).is_err());
    assert_eq!(read_text(&dir, file).unwrap(), "second");
    server.engine = Engine::Paper;
    import_zip(&dir, &server, &pack).unwrap();
    assert_eq!(read_text(&dir, file).unwrap(), "first");
    assert_eq!(
        fs::read_to_string(dir.join("server.jar")).unwrap(),
        "installed engine"
    );
    let backup = fs::read_dir(history(&dir).unwrap())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("server");
    assert_eq!(read_text(&backup, file).unwrap(), "second");
}

#[test]
fn interrupted_replacement_restores_the_previous_project() {
    let base = tempfile::tempdir().unwrap();
    let (server, dir) = fixture(base.path());
    fs::rename(&dir, base.path().join(format!(".previous-{}", server.id))).unwrap();
    recover(base.path()).unwrap();
    assert!(dir.join("server.properties").is_file());
}

#[test]
fn clean_world_retains_its_backup_and_sibling_files() {
    let base = tempfile::tempdir().unwrap();
    let (_, dir) = fixture(base.path());
    fs::create_dir(dir.join("world")).unwrap();
    fs::write(dir.join("world/level.dat"), b"previous world").unwrap();
    write_text(&dir, "config/settings.yml", "name: home", None).unwrap();
    reset_world(&dir, Engine::Paper, None).unwrap();
    assert!(!dir.join("world").exists());
    assert_eq!(
        read_text(&dir, "config/settings.yml").unwrap(),
        "name: home"
    );
    let snapshot = fs::read_dir(history(&dir).unwrap())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        fs::read(snapshot.join("server/world/level.dat")).unwrap(),
        b"previous world"
    );
}

pub(in crate::server) fn project_zip(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, body) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn export_opens_as_a_new_independent_server() {
    let base = tempfile::tempdir().unwrap();
    let (server, dir) = fixture(base.path());
    fs::create_dir(dir.join("world")).unwrap();
    fs::write(dir.join("world/level.dat"), "level").unwrap();
    let path = base.path().join("export.zip");
    export_zip(&dir, &server, &path).unwrap();
    let info = inspect_archive(&path).unwrap().unwrap();
    let preview = serde_json::to_value(&info).unwrap();
    assert_eq!(preview["name"], "Local");
    assert_eq!(preview["engine"], "paper");
    assert_eq!(preview["version"], "1.21");
    let new = tempfile::tempdir().unwrap();
    fs::write(new.path().join("server.jar"), "verified").unwrap();
    assert!(
        info.unpack_into(new.path(), Engine::Vanilla, "1.21")
            .is_err()
    );
    let info = inspect_archive(&path).unwrap().unwrap();
    info.unpack_into(new.path(), server.engine, &server.version)
        .unwrap();
    assert_eq!(
        fs::read(new.path().join("world/level.dat")).unwrap(),
        b"level"
    );
    assert_eq!(
        fs::read(new.path().join("server.jar")).unwrap(),
        b"verified"
    );
    assert!(dir.join("world/level.dat").is_file());
    assert!(!new.path().join(MANIFEST).exists());
}

#[test]
fn traditional_projects_keep_the_world_and_plugins_but_use_the_local_runtime() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Мир.zip");
    for prefix in ["", "Folder/", "Folder\\"] {
        let contents = [
            ("server.properties", "level-name=Spawn\n"),
            ("Spawn/level.dat", "world"),
            ("Spawn/datapacks/data.zip", "pack"),
            ("plugins/local.jar", "plugin"),
            ("config/config.yml", "config"),
            ("mods/mod.jar", "mod"),
            ("server.jar", "old"),
            ("paper-1.21.jar", "old"),
            ("eula.txt", "old"),
            ("start.cmd", "old"),
            ("logs/latest.log", "old"),
            ("selene-server.json", "old"),
            ("libraries/a.jar", "old"),
        ];
        let files = contents.map(|(file, contents)| (format!("{prefix}{file}"), contents));
        project_zip(
            &path,
            &files
                .iter()
                .map(|(f, c)| (f.as_str(), *c))
                .collect::<Vec<_>>(),
        );
        let info = inspect_archive(&path).unwrap().unwrap();
        let data = serde_json::to_value(&info).unwrap();
        assert_eq!(data["name"], "Мир");
        assert!(data["engine"].is_null() && data["version"].is_null());
        let target = tempfile::tempdir().unwrap();
        info.unpack_into(target.path(), Engine::Paper, "1.21")
            .unwrap();
        for (file, value) in contents {
            let item = target.path().join(file);
            if value == "old" {
                assert!(!item.exists(), "{file}");
            } else {
                assert_eq!(fs::read_to_string(item).unwrap(), value);
            }
        }
        assert!(path.exists());
    }
}

#[test]
fn an_unreadable_zip_is_left_for_the_pack_import_queue() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("broken.zip");
    fs::write(&path, b"incomplete").unwrap();
    assert!(inspect_archive(&path).unwrap().is_none());
}

#[test]
fn old_archives_work_and_changed_or_ambiguous_projects_are_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("legacy.zip");
    project_zip(
        &path,
        &[(
            MANIFEST,
            r#"{"format":1,"engine":"fabric","version":"1.21.4"}"#,
        )],
    );
    let info = inspect_archive(&path).unwrap().unwrap();
    assert_eq!(serde_json::to_value(&info).unwrap()["name"], "legacy");
    project_zip(&path, &[("server.properties", "changed")]);
    let target = tempfile::tempdir().unwrap();
    assert!(matches!(
        info.unpack_into(target.path(), Engine::Fabric, "1.21.4"),
        Err(Error::ContentChanged)
    ));
    project_zip(
        &path,
        &[("a/server.properties", ""), ("b/server.properties", "")],
    );
    assert!(inspect_archive(&path).is_err());
    project_zip(
        &path,
        &[("manifest.json", "{}"), ("overrides/server.properties", "")],
    );
    assert!(inspect_archive(&path).unwrap().is_none());
    project_zip(&path, &[("overrides/server.properties", "")]);
    assert!(inspect_archive(&path).unwrap().is_none());
    project_zip(
        &path,
        &[(MANIFEST, "not a manifest"), ("server.properties", "")],
    );
    assert!(inspect_archive(&path).is_err());
    assert_eq!(fs::read_dir(target.path()).unwrap().count(), 0);
}
