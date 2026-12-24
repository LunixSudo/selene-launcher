use super::*;

fn write_level(dir: &Path, name: &str, last_played: i64, game_type: i32) {
    let level = Value::Compound(HashMap::from([(
        "Data".into(),
        Value::Compound(HashMap::from([
            ("LevelName".into(), Value::String(name.into())),
            ("LastPlayed".into(), Value::Long(last_played)),
            ("GameType".into(), Value::Int(game_type)),
        ])),
    )]));
    fs::create_dir_all(dir).unwrap();
    let mut gz = GzEncoder::new(
        File::create(dir.join("level.dat")).unwrap(),
        Compression::default(),
    );
    gz.write_all(&fastnbt::to_bytes(&level).unwrap()).unwrap();
    gz.finish().unwrap();
}

#[test]
fn world_limit_counts_decoded_nbt_and_checks_the_gzip_footer() {
    let dir = tempfile::tempdir().unwrap();
    write_level(dir.path(), "Spawn", 1_000, 0);
    let path = dir.path().join("level.dat");
    let decoded = read_nbt(&path).unwrap();
    let limit = decoded.len() as u64;
    assert_eq!(read_nbt_limited(&path, limit).unwrap(), decoded);
    assert!(read_nbt_limited(&path, limit - 1).is_err());

    let mut incomplete = fs::read(&path).unwrap();
    incomplete.pop();
    fs::write(&path, &incomplete).unwrap();
    assert!(read_nbt_limited(&path, limit).is_err());
    assert_eq!(fs::read(path).unwrap(), incomplete);
}

#[test]
fn reads_worlds_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    write_level(&dir.path().join("saves/old"), "Old world", 1_000, 0);
    write_level(&dir.path().join("saves/new"), "Creative", 2_000, 1);
    fs::create_dir_all(dir.path().join("saves/broken")).unwrap();

    let worlds = worlds(dir.path()).unwrap();
    assert_eq!(worlds.len(), 2);
    assert_eq!(worlds[0].folder, "new");
    assert_eq!(worlds[0].game_mode, Some(GameMode::Creative));
    assert_eq!(worlds[1].name, "Old world");
}

#[test]
fn a_local_server_accepts_a_world_backed_up_by_the_launcher() {
    let base = tempfile::tempdir().unwrap();
    let game = base.path().join("instance");
    write_level(&game.join("saves/Spawn"), "Spawn", 1_000, 1);
    let archive = back_up_world(&game, &worlds(&game).unwrap()[0]).unwrap();
    let server = base.path().join("server-0000000000000001");
    write_level(&server.join("survival"), "Previous", 2_000, 0);
    fs::write(server.join("server.properties"), "level-name=survival\n").unwrap();
    crate::server::workspace::reset_world(&server, crate::server::Engine::Vanilla, Some(&archive))
        .unwrap();
    assert_eq!(read_world(&server.join("survival")).unwrap().name, "Spawn");
    let history = crate::server::workspace::history(&server).unwrap();
    let snapshot = fs::read_dir(history)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        read_world(&snapshot.join("server/survival")).unwrap().name,
        "Previous"
    );
}

#[test]
fn restores_copies_without_replacing_saved_or_unreadable_worlds() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path();
    assert!(world_backups(game).unwrap().is_empty());
    let original = game.join("saves/Home");
    write_level(&original, "Old", 1_000, 0);
    fs::create_dir(original.join("region")).unwrap();
    fs::write(original.join("region/r.0.0.mca"), b"region").unwrap();
    fs::write(original.join("session.lock"), b"locked").unwrap();
    let archive = back_up_world(game, &read_world(&original).unwrap()).unwrap();
    let bytes = fs::read(&archive).unwrap();
    write_level(&original, "Current", 2_000, 1);
    fs::create_dir(game.join("saves/Home (2)")).unwrap();
    fs::write(game.join("backups/notes.txt"), b"notes").unwrap();
    fs::create_dir(game.join("backups/folder.zip")).unwrap();
    let backups = world_backups(game).unwrap();
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].size, bytes.len() as u64);
    for expected in ["Home (3)", "Home (4)"] {
        let folder = restore_world(game, &backups[0]).unwrap();
        assert_eq!(folder, expected);
        let copy = game.join("saves").join(folder);
        assert_eq!(read_world(&copy).unwrap().name, "Old");
        assert_eq!(fs::read(copy.join("region/r.0.0.mca")).unwrap(), b"region");
        assert!(!copy.join("session.lock").exists());
    }
    assert_eq!(read_world(&original).unwrap().name, "Current");
    assert_eq!(fs::read(archive).unwrap(), bytes);
}

#[test]
fn only_a_current_backup_can_be_sent_to_trash() {
    let temp = tempfile::tempdir().unwrap();
    let game = temp.path();
    let dir = game.join("backups");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("home.zip");
    fs::write(&file, b"old").unwrap();
    let item = || world_backups(game).unwrap().pop().unwrap();
    assert_eq!(world_backup_path(game, &item()).unwrap(), file);
    for name in ["../home.zip", "home.json", "sub/home.zip", "folder.zip"] {
        let backup = WorldBackup {
            file: name.into(),
            ..item()
        };
        assert!(world_backup_path(game, &backup).is_err());
    }
    let old = item();
    fs::write(&file, b"replacement").unwrap();
    assert!(world_backup_path(game, &old).is_err());
    assert!(matches!(restore_world(game, &old), Err(Error::SaveChanged)));
    assert_eq!(fs::read(file).unwrap(), b"replacement");
}

fn backup_fixture(game: &Path, entries: &[(&str, &[u8])]) {
    let dir = game.join("backups");
    fs::create_dir_all(&dir).unwrap();
    let mut zip = zip::ZipWriter::new(File::create(dir.join("test.zip")).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for &(name, data) in entries {
        if name == "symlink" {
            zip.add_symlink(name, "../outside", options).unwrap();
        } else {
            zip.start_file(name, options).unwrap();
            zip.write_all(data).unwrap();
        }
    }
    zip.finish().unwrap();
}

#[test]
fn restores_a_flat_backup_even_if_saves_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path();
    write_level(game, "Flat", 1_000, 0);
    let level = fs::read(game.join("level.dat")).unwrap();
    backup_fixture(game, &[("level.dat", &level), ("session.lock", b"stale")]);
    let folder = restore_world(game, &world_backups(game).unwrap()[0]).unwrap();
    assert_eq!(worlds(game).unwrap()[0].name, "Flat");
    assert!(
        !game
            .join("saves")
            .join(folder)
            .join("session.lock")
            .exists()
    );
}

#[test]
fn restores_windows_zip_paths_and_skips_stale_locks() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path();
    write_level(game, "Home", 1_000, 0);
    let level = fs::read(game.join("level.dat")).unwrap();
    backup_fixture(
        game,
        &[
            (r"Home\level.dat", &level),
            (r"Home\region\r.0.0.mca", b"region"),
            (r"Home\session.lock", b"stale"),
        ],
    );
    assert_eq!(
        restore_world(game, &world_backups(game).unwrap()[0]).unwrap(),
        "Home"
    );
    assert_eq!(
        fs::read(game.join("saves/Home/region/r.0.0.mca")).unwrap(),
        b"region"
    );
    assert!(!game.join("saves/Home/session.lock").exists());
}

#[test]
fn rejects_damaged_and_ambiguous_backups_before_publishing_any_files() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path();
    write_level(&game.join("saves/Keep"), "Keep", 1_000, 0);
    let level = fs::read(game.join("saves/Keep/level.dat")).unwrap();
    for name in [
        "../escape",
        "/absolute",
        "C:/drive",
        "other/level.dat",
        "symlink",
        "Home/CON.txt",
        r"Home\..\file",
        r"Home/..\file",
        r"C:\drive",
        r"\\server\share",
        r"Home\NUL.txt",
        r"Home\level.dat",
    ] {
        backup_fixture(game, &[("Home/level.dat", &level), (name, b"data")]);
        assert!(
            restore_world(game, &world_backups(game).unwrap()[0]).is_err(),
            "{name}"
        );
    }
    backup_fixture(game, &[("level.dat", b"broken")]);
    assert!(restore_world(game, &world_backups(game).unwrap()[0]).is_err());
    fs::write(game.join("backups/test.zip"), b"broken").unwrap();
    for name in ["test.zip", "../other.zip", "missing.zip", "note.txt"] {
        let backup = WorldBackup {
            file: name.into(),
            ..world_backups(game).unwrap().pop().unwrap()
        };
        assert!(restore_world(game, &backup).is_err());
    }
    assert_eq!(fs::read_dir(game).unwrap().count(), 2);
    assert_eq!(fs::read_dir(game.join("saves")).unwrap().count(), 1);
    assert_eq!(fs::read(game.join("saves/Keep/level.dat")).unwrap(), level);
}

#[test]
fn backs_up_worlds_without_the_lock() {
    let dir = tempfile::tempdir().unwrap();
    let world = dir.path().join("saves/home");
    write_level(&world, "Home", 0, 0);
    fs::write(world.join("session.lock"), b"x").unwrap();

    let backup = back_up_world(dir.path(), &read_world(&world).unwrap()).unwrap();
    let archive = zip::ZipArchive::new(File::open(backup).unwrap()).unwrap();
    let names: Vec<String> = archive
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    assert_eq!(names, ["home/level.dat"]);
}

#[test]
fn only_a_readable_world_can_be_backed_up() {
    let root = tempfile::tempdir().unwrap();
    let world = root.path().join("saves/Home");
    write_level(&world, "Home", 0, 0);
    let expected = read_world(&world).unwrap();
    fs::remove_file(world.join("level.dat")).unwrap();
    for data in [None, Some(b"not a level")] {
        if let Some(data) = data {
            fs::write(world.join("level.dat"), data).unwrap();
        }
        assert!(back_up_world(root.path(), &expected).is_err());
    }
    assert!(world_backups(root.path()).unwrap().is_empty());
}

#[test]
fn only_lists_screenshots_that_can_be_opened() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("screenshots");
    fs::create_dir_all(&dir).unwrap();
    for name in ["Land.PNG", ".partial.png", "Home.png", "notes.txt"] {
        fs::write(dir.join(name), b"picture").unwrap();
    }
    let shots = screenshots(root.path()).unwrap();
    assert_eq!(shots.len(), 2);
    for shot in shots {
        assert_eq!(shot.current_path(root.path()).unwrap(), shot.path);
    }
}

#[test]
fn reserved_stems_stay_portable_with_extensions() {
    let root = tempfile::tempdir().unwrap();
    for name in ["Lpt²", "NuL.map", "CONOUT$", "com1.test.world", "AUX .test"] {
        let folder = folder_for(root.path(), name, "");
        assert!(crate::fs::portable_name(&folder), "{folder}");
    }
}

#[test]
fn long_world_names_leave_room_for_backup_dates_and_copy_numbers() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path();
    let name = "城".repeat(75);
    write_level(&game.join("saves").join(&name), "Castle", 0, 0);
    let path = back_up_world(game, &worlds(game).unwrap()[0]).unwrap();
    let file = path.file_name().unwrap().to_str().unwrap();
    assert!(file.len() <= 255);
    let folder = restore_world(game, &world_backups(game).unwrap()[0]).unwrap();
    assert_ne!(folder, name);
    assert!(game.join("saves").join(folder).join("level.dat").is_file());
}

#[test]
fn refusing_a_changed_world_preserves_its_files() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path();
    let dir = game.join("saves/Home");
    write_level(&dir, "Home", 500, 0);
    let expected = worlds(game).unwrap().pop().unwrap();
    write_level(&dir, "Home", 700, 0);
    let new_level = fs::read(dir.join("level.dat")).unwrap();
    assert!(matches!(
        expected.current_dir(game),
        Err(Error::SaveChanged)
    ));
    assert!(matches!(
        rename_world(game, &expected, "New"),
        Err(Error::SaveChanged)
    ));
    assert!(matches!(
        back_up_world(game, &expected),
        Err(Error::SaveChanged)
    ));
    assert_eq!(fs::read(dir.join("level.dat")).unwrap(), new_level);
    assert!(world_backups(game).unwrap().is_empty());
}

#[test]
fn rechecks_the_selected_screenshot_against_the_current_instance() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path();
    let dir = game.join("screenshots");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("home.png");
    fs::write(&file, b"old").unwrap();
    let mut shot = screenshots(game).unwrap().pop().unwrap();
    assert_eq!(shot.current_path(game).unwrap(), file);
    shot.path = game.join("other.png");
    assert!(matches!(shot.current_path(game), Err(Error::SaveChanged)));
    shot.path = file.clone();
    fs::write(&file, b"new picture").unwrap();
    assert!(matches!(shot.current_path(game), Err(Error::SaveChanged)));
    assert_eq!(fs::read(file).unwrap(), b"new picture");
}

#[test]
fn renames_worlds() {
    let dir = tempfile::tempdir().unwrap();
    write_level(&dir.path().join("saves/home"), "Home", 0, 0);

    let target = rename_world(dir.path(), &worlds(dir.path()).unwrap()[0], "Castle").unwrap();

    let worlds = worlds(dir.path()).unwrap();
    assert_eq!(worlds[0].name, "Castle");
    assert_eq!(worlds[0].folder, "Castle");
    assert_eq!(worlds[0].folder, target);
    assert_eq!(worlds[0].game_mode, Some(GameMode::Survival));
}

#[test]
fn rename_returns_the_chosen_folder_when_another_world_has_that_name() {
    let dir = tempfile::tempdir().unwrap();
    let saves = dir.path().join("saves");
    write_level(&saves.join("home"), "Home", 0, 0);
    let home = worlds(dir.path()).unwrap().pop().unwrap();
    write_level(&saves.join("Castle"), "Castle", 0, 0);

    let folder = rename_world(dir.path(), &home, "Castle").unwrap();
    assert_eq!(folder, "Castle (2)");
    assert!(saves.join(folder).join("level.dat").is_file());
    assert_eq!(worlds(dir.path()).unwrap().len(), 2);
}

#[test]
fn picks_folder_names_windows_accepts() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("Castle")).unwrap();
    assert_eq!(folder_for(dir.path(), "Castle", "home"), "Castle (2)");
    assert_eq!(folder_for(dir.path(), "castle", "Castle"), "castle");
    assert_eq!(folder_for(dir.path(), "a/b: c?", "home"), "a_b_ c_");
    assert_eq!(folder_for(dir.path(), "con", "home"), "con_");
    assert_eq!(folder_for(dir.path(), "Base. ", "home"), "Base");
    assert_eq!(folder_for(dir.path(), "...", "home"), "World");
}

#[test]
fn refuses_paths_outside_saves() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("saves")).unwrap();
    assert!(world_dir(dir.path(), "..").is_err());
    assert!(world_dir(dir.path(), "../saves").is_err());
}

#[test]
fn keeps_unknown_server_fields() {
    let dir = tempfile::tempdir().unwrap();
    let first = Server {
        name: "Hub".into(),
        address: "mc.example.com".into(),
        icon: None,
    };
    save_servers(dir.path(), std::slice::from_ref(&first), &[]).unwrap();
    assert!(matches!(
        save_servers(dir.path(), &[], &[]),
        Err(Error::ServerListChanged)
    ));

    let mut root: Value =
        fastnbt::from_bytes(&fs::read(dir.path().join(SERVERS_FILE)).unwrap()).unwrap();
    if let Value::Compound(root) = &mut root
        && let Some(Value::List(entries)) = root.get_mut("servers")
        && let Value::Compound(entry) = &mut entries[0]
    {
        entry.insert("acceptTextures".into(), Value::Byte(1));
        root.insert("custom".into(), Value::Int(17));
    }
    fs::write(
        dir.path().join(SERVERS_FILE),
        fastnbt::to_bytes(&root).unwrap(),
    )
    .unwrap();

    let renamed = Server {
        name: "Lobby".into(),
        ..first.clone()
    };
    save_servers(dir.path(), &[renamed], &[first]).unwrap();
    let saved: Value =
        fastnbt::from_bytes(&fs::read(dir.path().join(SERVERS_FILE)).unwrap()).unwrap();
    let text = format!("{saved:?}");
    assert!(text.contains("acceptTextures"));
    assert!(text.contains("custom"));
    assert_eq!(servers(dir.path()).unwrap()[0].name, "Lobby");
}

#[test]
fn a_server_list_above_the_nbt_limit_is_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(SERVERS_FILE);
    File::create(&path)
        .unwrap()
        .set_len(MAX_NBT_BYTES + 1)
        .unwrap();
    assert!(matches!(servers(dir.path()), Err(Error::InvalidServerList)));
    assert!(matches!(
        save_servers(dir.path(), &[], &[]),
        Err(Error::InvalidServerList)
    ));
    assert_eq!(fs::metadata(path).unwrap().len(), MAX_NBT_BYTES + 1);
}

#[test]
fn never_replaces_unreadable_or_partial_server_lists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(SERVERS_FILE);
    let malformed = Value::Compound(HashMap::from([(
        "servers".into(),
        Value::List(vec![Value::Compound(HashMap::new())]),
    )]));
    for bytes in [
        vec![1, 2, 3],
        fastnbt::to_bytes(&Value::Compound(HashMap::new())).unwrap(),
        fastnbt::to_bytes(&malformed).unwrap(),
    ] {
        fs::write(&path, &bytes).unwrap();
        assert!(matches!(servers(dir.path()), Err(Error::InvalidServerList)));
        assert!(matches!(
            save_servers(dir.path(), &[], &[]),
            Err(Error::InvalidServerList)
        ));
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
