use std::fs;
use std::path::Path;

use super::*;

struct Fixture {
    temp: tempfile::TempDir,
    roots: Locations,
    library: Instances,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let roots = Locations {
            selene: base.join("Selene"),
            data: base.join("Roaming"),
            local: base.join("Local"),
            home: base.join("Home"),
            documents: base.join("Documents"),
        };
        let library = Instances::new(base.join("Selene/instances"));
        Self {
            temp,
            roots,
            library,
        }
    }

    fn discover(&self) -> Discovery {
        self.roots.discover(&[])
    }

    fn prism(&self) -> PathBuf {
        let path = self.roots.data.join("PrismLauncher/instances/slot");
        put(
            &path,
            "instance.cfg",
            "[General]\nname=Ночной мир\nJavaPath=ignore\nJvmArgs=-Xignore",
        );
        put(
            &path,
            "mmc-pack.json",
            r#"{"components":[
          {"uid":"net.minecraft","version":"1.21.4"},
          {"uid":"net.fabricmc.intermediary","version":"1.21.4"},
          {"uid":"net.fabricmc.fabric-loader","version":"0.16.9"}
        ]}"#,
        );
        let game = path.join(".minecraft");
        fs::create_dir_all(&game).unwrap();
        game
    }
}

fn put(dir: &Path, file: &str, data: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

#[test]
fn no_launchers_creates_nothing() {
    let fixture = Fixture::new();
    let result = fixture.discover();
    assert!(result.instances.is_empty());
    assert_eq!(result.skipped, 0);
    assert_eq!(fs::read_dir(fixture.temp.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn prism_transfers_a_playable_copy_with_worlds_and_mod_data() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    let files = [
        "saves/Луна/level.dat",
        "saves/Луна/region/r.-1.4.mca",
        "saves/Луна/datapacks/travel.zip",
        "saves/Луна/playerdata/player.dat",
        "saves/Луна/advancements/player.json",
        "saves/Луна/stats/player.json",
        "saves/Луна/DIM-1/region/r.0.0.mca",
        "saves/Луна/serverconfig/server.toml",
        "saves/Луна/entities/r.0.0.mca",
        "mods/iris.jar",
        "mods/sodium.jar.disabled",
        "config/mod.toml",
        "custom_mod/map.dat",
        "options.txt",
        "optionsof.txt",
        "optionsshaders.txt",
        "hotbar.nbt",
        "screenshots/sky.png",
        "servers.dat",
        "resourcepacks/stars/pack.mcmeta",
        "datapacks/day.zip",
        "shaderpacks/sky.zip",
        "kubejs/startup_scripts/entry.js",
        "defaultconfigs/world.toml",
        "journeymap/data/map.png",
    ];
    let excluded = [
        "launcher_profiles.json",
        "accounts.json",
        "logs/latest.log",
        "assets/foo",
        "runtime/java.exe",
        "versions/1.21.4/1.21.4.jar",
        "saves/Луна/session.lock",
        ".env",
        "config/.secrets/key.txt",
    ];
    for name in files.into_iter().chain(excluded) {
        put(&game, name, name);
    }
    fs::create_dir_all(game.join("saves/Луна/empty")).unwrap();

    let mut discovery = fixture.discover();
    assert_eq!(discovery.skipped, 0);
    assert_eq!(discovery.instances.len(), 1);
    let candidate = discovery.instances.pop().unwrap();
    assert_eq!(candidate.name, "Ночной мир");
    assert_eq!(candidate.loader.as_ref().unwrap().loader, Loader::Fabric);
    assert!(
        !serde_json::to_string(&candidate)
            .unwrap()
            .contains("Roaming")
    );
    let instance = fixture
        .library
        .import_external(candidate, None, None, |_| {})
        .await
        .unwrap();
    assert_eq!(instance.version, "1.21.4");
    assert_eq!(instance.java_args, "");
    assert!(instance.java_path.is_none());
    let copy = fixture.library.game_dir(&instance.id);
    for name in files {
        assert_eq!(fs::read_to_string(copy.join(name)).unwrap(), name);
    }
    assert!(copy.join("saves/Луна/empty").is_dir());
    for name in excluded {
        assert!(!copy.join(name).exists(), "{name}");
        assert!(game.join(name).exists());
    }
    put(&copy, "saves/Луна/level.dat", "new progress");
    assert_eq!(
        fs::read_to_string(game.join("saves/Луна/level.dat")).unwrap(),
        "saves/Луна/level.dat"
    );
}

#[tokio::test]
async fn lunar_combines_the_correct_mods_with_shared_worlds() {
    let fixture = Fixture::new();
    let global = fixture.roots.minecraft();
    let lunar = fixture.roots.home.join(".lunarclient/profiles/lunar/1.21");
    put(&global, "saves/Shared/level.dat", "overworld");
    put(&global, "mods/unrelated.jar", "other profile");
    put(&global, "shaderpacks/sea.zip", "sea");
    put(&lunar, "mods/fabric-1.21.4/iris.jar", "1.21.4");
    put(&lunar, "mods/fabric-1.21.5/demo.jar", "1.21.5");
    let result = fixture.discover();
    assert_eq!(result.instances.len(), 2);
    let source = result
        .instances
        .into_iter()
        .find(|i| i.version == "1.21.4")
        .unwrap();
    assert!(source.shared);
    assert_eq!(source.unpinned_loader(), Some((Loader::Fabric, "1.21.4")));
    let instance = fixture
        .library
        .import_external(source, Some("0.16.9".into()), None, |_| {})
        .await
        .unwrap();
    let copy = fixture.library.game_dir(&instance.id);
    assert_eq!(instance.loader.as_ref().unwrap().version, "0.16.9");
    assert_eq!(
        fs::read_to_string(copy.join("mods/iris.jar")).unwrap(),
        "1.21.4"
    );
    assert!(!copy.join("mods/demo.jar").exists());
    assert!(!copy.join("mods/unrelated.jar").exists());
    assert!(copy.join("saves/Shared/level.dat").exists());
    assert!(copy.join("shaderpacks/sea.zip").exists());
}

#[tokio::test]
async fn isolated_lunar_profile_does_not_borrow_global_saves() {
    let fixture = Fixture::new();
    let global = fixture.roots.minecraft();
    let dir = fixture
        .roots
        .home
        .join(".lunarclient/profiles/modpacks/island");
    put(&global, "saves/Shared/level.dat", "other worlds");
    put(
        &dir,
        "profile.json",
        r#"{"name":"Islands","minecraftVersion":"1.20.1","modLoader":"forge","loaderVersion":"47.3.0","isolated":true}"#,
    );
    put(&dir, ".minecraft/saves/Island/level.dat", "island");
    put(&dir, ".minecraft/mods/boats.jar", "boats");
    let item = fixture.discover().instances.pop().unwrap();
    assert_eq!(item.name, "Islands");
    assert!(!item.shared);
    let instance = fixture
        .library
        .import_external(item, None, None, |_| {})
        .await
        .unwrap();
    let copy = fixture.library.game_dir(&instance.id);
    assert!(!copy.join("saves/Shared").exists());
    assert!(copy.join("saves/Island/level.dat").exists());
    assert!(copy.join("mods/boats.jar").exists());
}

#[tokio::test]
async fn official_launcher_profiles_retain_their_versions_and_game_directories() {
    let fixture = Fixture::new();
    let root = fixture.roots.minecraft();
    let custom = fixture.roots.home.join("custom pack");
    put(&root, "saves/Common/level.dat", "common");
    put(&custom, "saves/Private/level.dat", "custom");
    put(&custom, "screenshots/sky.png", "photo");
    put(&custom, "Documents/letter.txt", "not a game file");
    put(
        &root,
        "versions/1.21.4/1.21.4.json",
        r#"{"id":"1.21.4","type":"release"}"#,
    );
    put(
        &root,
        "versions/1.9/1.9.json",
        r#"{"id":"1.9","type":"release"}"#,
    );
    put(
        &root,
        "versions/custom/custom.json",
        r#"{"inheritsFrom":"1.21.1","libraries":[{"name":"net.neoforged:neoforge:21.1.13"}]}"#,
    );
    let profiles = serde_json::json!({"profiles":{
        "active":{"type":"latest-release"},
        "separate":{"name":"Modded","gameDir":custom,"lastVersionId":"fabric-loader-0.16.5-1.21.1"},
        "alternate":{"name":"Custom loader","lastVersionId":"custom"},
        "forge":{"name":"Forge","lastVersionId":"1.20.1-forge-47.4.0"},
        "unknown":{"lastVersionId":"does-not-exist"},
        "broken":{"gameDir":"../../other", "lastVersionId":"1.20.1"}
    }});
    for filename in [
        "launcher_profiles_microsoft_store.json",
        "launcher_profiles.json",
    ] {
        put(&root, filename, &profiles.to_string());
    }
    let scan = fixture.discover();
    assert_eq!(scan.instances.len(), 4);
    assert_eq!(scan.instances.iter().filter(|i| i.shared).count(), 3);
    assert!(
        scan.instances
            .iter()
            .any(|i| i.version == "1.21.4" && i.loader.is_none())
    );
    let neo = scan
        .instances
        .iter()
        .find(|i| i.name == "Custom loader")
        .unwrap();
    assert_eq!(neo.loader.as_ref().unwrap().loader, Loader::NeoForge);
    let item = scan
        .instances
        .into_iter()
        .find(|i| i.name == "Modded")
        .unwrap();
    let instance = fixture
        .library
        .import_external(item, None, None, |_| {})
        .await
        .unwrap();
    let copy = fixture.library.game_dir(&instance.id);
    assert_eq!(instance.version, "1.21.1");
    assert_eq!(instance.loader.unwrap().version, "0.16.5");
    assert!(copy.join("saves/Private/level.dat").exists());
    assert!(!copy.join("saves/Common").exists());
    assert!(!copy.join("Documents").exists());
    assert!(!copy.join("launcher_profiles.json").exists());
}

#[test]
fn a_named_profile_claims_its_version_folder_only_once() {
    let fixture = Fixture::new();
    let root = fixture.roots.minecraft();
    for version in ["1.21.4", "1.20.1"] {
        let path = root.join("versions").join(version);
        put(&path, "saves/Main/level.dat", "world");
        put(&path, &format!("{version}.json"), r#"{"type":"release"}"#);
    }
    let profiles = serde_json::json!({"profiles":{
        "named":{"name":"Город","gameDir":root.join("versions/1.21.4"),"lastVersionId":"1.21.4"}
    }});
    put(&root, "launcher_profiles.json", &profiles.to_string());
    let scan = fixture.discover();
    assert_eq!(scan.instances.len(), 2);
    assert!(
        scan.instances
            .iter()
            .any(|i| i.name == "Город" && !i.shared)
    );
    assert!(scan.instances.iter().any(|i| i.version == "1.20.1"));
}

#[test]
fn other_launchers_and_unreadable_metadata_are_independent() {
    let fixture = Fixture::new();
    let roots = &fixture.roots;
    put(&roots.data, "MultiMC/multimc.cfg", "InstanceDir=custom");
    put(
        &roots.data,
        "MultiMC/custom/Test/mmc-pack.json",
        r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"},{"uid":"org.quiltmc.quilt-loader","version":"0.23.1"}]}"#,
    );
    put(
        &roots.data,
        "MultiMC/custom/Test/minecraft/saves/Home/level.dat",
        "data",
    );
    put(
        &roots.data,
        "ATLauncher/instances/old/instance.json",
        r#"{"id":"1.19.4","launcher":{"name":"Old","loaderVersion":{"type":"Forge","version":"45.2.0"}}}"#,
    );
    put(
        &roots.home,
        "curseforge/minecraft/Instances/cf/minecraftinstance.json",
        r#"{"name":"Curse","gameVersion":"1.20.1","baseModLoader":{"name":"forge-47.3.0-1.20.1"}} "#,
    );
    put(
        &roots.home,
        "curseforge/minecraft/Instances/error/minecraftinstance.json",
        "{",
    );
    put(
        &roots.data,
        "PrismLauncher/instances/unsafe/mmc-pack.json",
        r#"{"components":[{"uid":"net.minecraft","version":"../../invalid"}]}"#,
    );
    put(
        &roots.data,
        "ATLauncher/instances/bad/instance.json",
        r#"{"id":"1.20.1","launcher":{"loaderVersion":{"type":"Fabric","version":"../../1"}}}"#,
    );
    put(
        &roots.data,
        "gdlauncher_next/instances/Legacy/config.json",
        r#"{"loader":{"loaderType":"vanilla","mcVersion":"1.17"}}"#,
    );
    put(
        &roots.data,
        "com.modrinth.theseus/profiles/Render/profile.json",
        r#"{"metadata":{"name":"Render","game_version":"1.21","loader":"fabric","loader_version":{"id":"0.16.8"}}}"#,
    );
    let scan = fixture.discover();
    assert_eq!(scan.skipped, 3);
    assert_eq!(scan.instances.len(), 5);
    assert!(
        scan.instances
            .iter()
            .any(|i| i.name == "Curse" && i.loader.as_ref().unwrap().version == "47.3.0")
    );
    assert!(
        scan.instances
            .iter()
            .any(|i| i.launcher == "MultiMC" && i.loader.as_ref().unwrap().loader == Loader::Quilt)
    );
    assert!(
        scan.instances
            .iter()
            .any(|i| i.name == "Old" && i.version == "1.19.4")
    );
}

fn modrinth(fixture: &Fixture) -> (PathBuf, rusqlite::Connection) {
    let path = fixture.roots.data.join("ModrinthApp");
    fs::create_dir_all(&path).unwrap();
    let db = rusqlite::Connection::open(path.join("app.db")).unwrap();
    (path, db)
}

#[tokio::test]
async fn modrinth_reads_the_applied_content_set_from_a_live_wal() {
    let fixture = Fixture::new();
    let (root, db) = modrinth(&fixture);
    let custom = fixture.roots.home.join("Мой каталог #1");
    db.execute_batch("
        PRAGMA journal_mode=WAL;
        CREATE TABLE settings(id INTEGER, custom_dir TEXT);
        CREATE TABLE instances(id TEXT, path TEXT, name TEXT, applied_content_set_id TEXT);
        CREATE TABLE instance_content_sets(id TEXT, instance_id TEXT, game_version TEXT, loader TEXT, loader_version TEXT);
        CREATE TABLE hidden_instances(instance_id TEXT);
        CREATE TABLE instance_quarantines(instance_id TEXT);
        INSERT INTO instances VALUES ('1','Night','Луна','current'), ('2','Hidden','H','other'), ('3','Temp','T','bad');
        INSERT INTO instance_content_sets VALUES
          ('current','1','1.21.1','fabric','0.16.8'),
          ('older','1','1.20.1','forge','47.1.1'),
          ('other','2','1.20.1','vanilla',NULL),
          ('bad','3','1.20.1','vanilla',NULL);
        INSERT INTO hidden_instances VALUES('2');
        INSERT INTO instance_quarantines VALUES('3');").unwrap();
    db.execute(
        "INSERT INTO settings VALUES (0, ?1)",
        [custom.to_str().unwrap()],
    )
    .unwrap();
    for dir in ["Night", "Hidden", "Temp"] {
        put(
            &custom.join("profiles").join(dir),
            "saves/Day/level.dat",
            "bytes",
        );
    }
    let wal = root.join("app.db-wal");
    let before = fs::read(&wal).unwrap();
    let scan = fixture.discover();
    assert_eq!(scan.skipped, 0);
    assert_eq!(scan.instances.len(), 1);
    let item = scan.instances.into_iter().next().unwrap();
    assert_eq!(item.name, "Луна");
    assert_eq!(item.version, "1.21.1");
    assert_eq!(item.loader.as_ref().unwrap().version, "0.16.8");
    let imported = fixture
        .library
        .import_external(item, None, None, |_| {})
        .await
        .unwrap();
    assert!(
        fixture
            .library
            .game_dir(&imported.id)
            .join("saves/Day/level.dat")
            .is_file()
    );
    assert_eq!(before, fs::read(&wal).unwrap());
    assert_eq!(db.total_changes(), 10);
}

#[test]
fn old_modrinth_database_stays_byte_identical_and_no_sidecars_are_created() {
    let fixture = Fixture::new();
    let (root, db) = modrinth(&fixture);
    db.execute_batch("
        CREATE TABLE profiles(path TEXT, name TEXT, game_version TEXT, mod_loader TEXT, mod_loader_version TEXT);
        INSERT INTO profiles VALUES
          ('Day','Sky','1.21.4','vanilla',NULL),('../Other','Wrong','1.21.1','quilt','0.26.3');").unwrap();
    drop(db);
    put(&root, "profiles/Day/options.txt", "settings");
    let path = root.join("app.db");
    let original = fs::read(&path).unwrap();
    let scan = fixture.discover();
    assert_eq!(scan.instances.len(), 1);
    assert_eq!(scan.instances[0].name, "Sky");
    assert_eq!(scan.skipped, 1);
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}

fn measure(scan: &Discovery) -> Vec<Inventory> {
    let mut list = Vec::new();
    scan.measure(
        |_, stats| {
            list.push(stats.unwrap());
            true
        },
        || false,
    );
    list
}

#[test]
fn preview_counts_only_files_the_copy_includes() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    for file in [
        "saves/W/level.dat",
        "saves/W/level.dat_old",
        "saves/W/datapacks/M.zip",
        "mods/one.jar",
        "mods/two.jar.disabled",
        "mods/1.21.4/three.jar",
        "mods/meta.json",
        "screenshots/sky.png",
        "assets_backup_for_mod/test",
        "shaderpacks/sea.zip",
        "resourcepacks/moon.zip",
    ] {
        put(&game, file, "x");
    }
    put(&game, "logs/latest.log", "debug");
    let scan = fixture.discover();
    let counts = measure(&scan);
    assert_eq!(
        (counts[0].mods, counts[0].worlds, counts[0].bytes),
        (3, 1, 11)
    );
    assert!(counts[0].removable);
    scan.measure(|_, _| panic!("measurement cancelled"), || true);
    put(&game, "config/.env", "private");
    let protected = measure(&scan)[0];
    assert_eq!(protected.bytes, 11);
    assert!(!protected.removable);
}

impl Fixture {
    fn one(&self) -> ExternalInstance {
        let mut found = self.discover();
        assert_eq!(found.instances.len(), 1);
        found.instances.pop().unwrap()
    }

    async fn transfer(&self) -> Instance {
        self.library
            .import_external(self.one(), None, None, |_| {})
            .await
            .unwrap()
    }

    async fn uncommitted(&self) {
        assert_eq!(self.library.list().await.unwrap().len(), 0);
        assert_eq!(fs::read_dir(&self.library.root).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn busy_world_is_listed_but_the_copy_waits_for_a_retry() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    put(&game, "saves/Busy/level.dat", "world");
    put(&game, "saves/Busy/session.lock", "busy");
    let file = fs::File::options()
        .read(true)
        .write(true)
        .open(game.join("saves/Busy/session.lock"))
        .unwrap();
    file.try_lock().unwrap();
    assert_eq!(measure(&fixture.discover())[0].worlds, 1);
    let result = fixture
        .library
        .import_external(fixture.one(), None, None, |_| {})
        .await;
    assert!(matches!(result, Err(Error::SaveChanged)));
    fixture.uncommitted().await;
    drop(file);
    let saved = fixture.transfer().await;
    assert!(
        fixture
            .library
            .game_dir(&saved.id)
            .join("saves/Busy/level.dat")
            .exists()
    );
    assert!(game.join("saves/Busy/session.lock").exists());
}

#[tokio::test]
#[ignore = "requires JDK 11 or later"]
async fn java_world_lock_blocks_import_and_recycling_until_released() {
    use std::process::Stdio;
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::process::Command;
    use tokio::time::timeout;

    let fixture = Fixture::new();
    let game = fixture.prism();
    put(&game, "saves/W/level.dat", "world");
    put(&game, "saves/W/session.lock", "☃");
    let local = fixture.transfer().await;
    let other = Instances::new(fixture.temp.path().join("second-library"));
    let probe = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/WorldLock.java");
    let session = game.join("saves/W/session.lock");
    let mut java = Command::new("java")
        .args([&probe, &session])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("start the Java world lock fixture");
    let mut lines = BufReader::new(java.stdout.take().unwrap()).lines();
    let ready = timeout(Duration::from_secs(30), lines.next_line())
        .await
        .expect("Java did not report its lock")
        .unwrap();
    assert_eq!(ready.as_deref(), Some("locked"));

    let import = || other.import_external(fixture.one(), None, None, |_| {});
    let recycle = || {
        let probe = probe.clone();
        let session = session.clone();
        fixture.library.recycle_original(
            fixture.one(),
            &local.id,
            local.created_at,
            |_| {},
            move |_| {
                drop(fs::File::open(&session)?);
                let attempt = std::process::Command::new("java")
                    .args([probe, session])
                    .output()?;
                assert!(attempt.status.success());
                assert_eq!(String::from_utf8_lossy(&attempt.stdout).trim(), "busy");
                Ok(())
            },
        )
    };
    let copied = import().await.map(|_| ());
    let recycled = recycle().await;
    assert!(
        matches!(copied, Err(Error::SaveChanged)) && matches!(recycled, Err(Error::SaveChanged)),
        "while locked by Java, import returned {copied:?} and recycle returned {recycled:?}"
    );
    assert_eq!(other.list().await.unwrap().len(), 0);
    assert_eq!(fs::read(game.join("saves/W/level.dat")).unwrap(), b"world");

    drop(java.stdin.take());
    let status = timeout(Duration::from_secs(10), java.wait())
        .await
        .expect("Java did not release its lock")
        .unwrap();
    assert!(status.success());
    import().await.unwrap();
    recycle().await.unwrap();
}

#[tokio::test]
async fn running_out_of_space_or_changing_a_world_keeps_the_library_clean() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    let save = "saves/Busy/level.dat";
    put(&game, save, "old");
    let result = fixture
        .library
        .import_external(fixture.one(), None, Some(2), |_| panic!("no writes"))
        .await;
    assert!(
        matches!(result, Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::StorageFull)
    );
    fixture.uncommitted().await;
    let origin = game.clone();
    let result = fixture
        .library
        .import_external(fixture.one(), None, None, move |p| {
            if p.verifying && p.bytes_copied == 0 {
                put(&origin, save, "new");
            }
        })
        .await;
    assert!(matches!(result, Err(Error::ContentChanged)));
    fixture.uncommitted().await;
    assert_eq!(fs::read_to_string(game.join(save)).unwrap(), "new");
}

#[tokio::test]
async fn a_concurrent_retry_creates_one_copy_and_keeps_existing_names() {
    let fixture = Fixture::new();
    put(&fixture.prism(), "options.txt", "a");
    let other = fixture
        .library
        .create("Ночной мир", "1.21.1", None)
        .await
        .unwrap();
    let source = fixture.one();
    let (a, b) = tokio::join!(
        fixture
            .library
            .import_external(source.clone(), None, None, |_| {}),
        fixture.library.import_external(source, None, None, |_| {}),
    );
    let (Ok(copy), Err(Error::ContentChanged)) = (if a.is_ok() { (a, b) } else { (b, a) }) else {
        panic!("one caller should have imported the source");
    };
    assert_ne!(copy.id, other.id);
    assert_eq!(copy.name, "Ночной мир (Prism Launcher)");
    let library = Instances::new(&fixture.library.root);
    let saved = library.list().await.unwrap();
    assert_eq!(saved.len(), 2);
    assert!(fixture.roots.discover(&saved).instances[0].imported);
    let cloned = library
        .duplicate(&copy.id, copy.created_at, "Extra")
        .await
        .unwrap();
    assert!(cloned.imported_from.is_none());
}

#[tokio::test]
async fn world_folder_names_are_not_mistaken_for_files_or_launcher_credentials() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    for folder in ["session.lock", "accounts", "world.key"] {
        put(&game, &format!("saves/{folder}/level.dat"), "world");
        put(&game, &format!("saves/{folder}/session.lock"), "lock");
    }
    put(&game, "config/accounts.json", "private");
    assert_eq!(measure(&fixture.discover())[0].worlds, 3);
    let instance = fixture.transfer().await;
    let copied = fixture.library.game_dir(&instance.id);
    for folder in ["session.lock", "accounts", "world.key"] {
        let world = copied.join("saves").join(folder);
        assert!(world.join("level.dat").is_file());
        assert!(!world.join("session.lock").exists());
    }
    assert!(!copied.join("config/accounts.json").exists());
}

#[tokio::test]
async fn cleanup_stops_if_local_files_change_during_verification() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    let world = "saves/W/level.dat";
    put(&game, world, "original");
    let local = fixture.transfer().await;
    let destination = fixture.library.game_dir(&local.id);
    let result = fixture
        .library
        .recycle_original(
            fixture.one(),
            &local.id,
            local.created_at,
            move |progress| {
                if progress.verifying && progress.bytes_copied == progress.total_bytes {
                    put(&destination, world, "changed");
                }
            },
            |_| panic!("copy changed before recycling"),
        )
        .await;
    assert!(matches!(result, Err(Error::ContentChanged)));
    assert_eq!(fs::read_to_string(game.join(world)).unwrap(), "original");
}

#[tokio::test]
async fn cleanup_rechecks_every_byte_and_only_recycles_the_selected_original() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    let world = "saves/W/level.dat";
    put(&game, world, "one");
    let local = fixture.transfer().await;
    let destination = fixture.library.game_dir(&local.id);
    put(&destination, world, "two");
    let mismatch = fixture
        .library
        .recycle_original(
            fixture.one(),
            &local.id,
            local.created_at,
            |_| {},
            |_| panic!("changed copy"),
        )
        .await;
    assert!(matches!(mismatch, Err(Error::ContentChanged)));
    put(&destination, world, "one");
    let wrong = fixture
        .library
        .create("Other", "1.21.4", local.loader.clone())
        .await
        .unwrap();
    let rejected = fixture
        .library
        .recycle_original(
            fixture.one(),
            &wrong.id,
            wrong.created_at,
            |_| {},
            |_| panic!("wrong selection"),
        )
        .await;
    assert!(matches!(rejected, Err(Error::ContentChanged)));
    let denied = fixture
        .library
        .recycle_original(
            fixture.one(),
            &local.id,
            local.created_at,
            |_| {},
            |_| Err(std::io::ErrorKind::PermissionDenied.into()),
        )
        .await;
    assert!(matches!(denied, Err(Error::Io { .. })));
    assert!(game.join(world).is_file());
    let trash = fixture.temp.path().join("mock-trash");
    let output = trash.clone();
    let expected = game.parent().unwrap().to_owned();
    fixture
        .library
        .recycle_original(
            fixture.one(),
            &local.id,
            local.created_at,
            |_| {},
            move |dir| {
                assert_eq!(dir, expected);
                fs::rename(dir, output)
            },
        )
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(trash.join(".minecraft").join(world)).unwrap(),
        "one"
    );
    assert_eq!(fs::read_to_string(destination.join(world)).unwrap(), "one");
    assert!(fixture.discover().instances.is_empty());
}

#[tokio::test]
async fn cleanup_is_refused_when_source_contains_uncopied_files_or_another_profile_uses_it() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    put(&game, "saves/W/level.dat", "one");
    let local = fixture.transfer().await;
    let candidate = fixture.one();
    put(&game, "config/.env", "private");
    let result = fixture
        .library
        .recycle_original(
            candidate,
            &local.id,
            local.created_at,
            |_| {},
            |_| panic!("skipped files"),
        )
        .await;
    assert!(matches!(result, Err(Error::ContentChanged)));
    let profiles = serde_json::json!({"profiles":{"shared":{"name":"Shared","gameDir":game,"lastVersionId":"1.21.4"}}});
    put(
        &fixture.roots.minecraft(),
        "launcher_profiles.json",
        &profiles.to_string(),
    );
    let scan = fixture.discover();
    assert_eq!(scan.instances.len(), 2);
    assert!(
        scan.instances
            .iter()
            .all(|i| i.shared && i.removable.is_none())
    );
    assert!(game.join("config/.env").is_file());
}

#[test]
fn prism_backups_outside_the_game_are_never_removed() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    put(&game, "options.txt", "options");
    put(game.parent().unwrap(), "backups/Day.zip", "backup");
    assert!(fixture.one().removable.is_none());
}

#[tokio::test]
async fn carbon_follows_the_configured_runtime_and_copies_only_the_selected_game() {
    let fixture = Fixture::new();
    let runtime = fixture.roots.home.join("custom-runtime");
    put(
        &fixture.roots.data,
        "gdlauncher_carbon/runtime_path_override",
        runtime.to_str().unwrap(),
    );
    for name in ["Alpha", "Beta"] {
        let dir = runtime.join("instances").join(name);
        let config = serde_json::json!({"name":name,"game_configuration":{"version":{
            "release":"1.21.1","modloaders":[{"type":"Neoforge","version":"21.1.113"}]}}});
        put(&dir, "instance.json", &config.to_string());
        put(&dir, "instance/saves/Day/level.dat", name);
        put(&dir, "instance/mods/example.jar", name);
        put(&dir, "instance/config/example.toml", name);
    }
    let scan = fixture.discover();
    assert_eq!(scan.instances.len(), 2);
    let beta = scan
        .instances
        .into_iter()
        .find(|i| i.name == "Beta")
        .unwrap();
    let local = fixture
        .library
        .import_external(beta, None, None, |_| {})
        .await
        .unwrap();
    let game = fixture.library.game_dir(&local.id);
    assert_eq!(local.loader.unwrap().loader, Loader::NeoForge);
    assert_eq!(
        fs::read_to_string(game.join("saves/Day/level.dat")).unwrap(),
        "Beta"
    );
    assert_eq!(
        fs::read_to_string(game.join("config/example.toml")).unwrap(),
        "Beta"
    );
    assert_eq!(fixture.library.list().await.unwrap().len(), 1);
    let remaining = fixture
        .roots
        .discover(&fixture.library.list().await.unwrap());
    assert!(
        remaining
            .instances
            .iter()
            .all(|i| i.imported == (i.name == "Beta"))
    );
}

#[tokio::test]
async fn linked_world_folders_are_not_followed() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    let private = fixture.temp.path().join("unrelated");
    put(&private, "save/level.dat", "not a local world");
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_dir(&private, game.join("saves")) {
        if error.raw_os_error() == Some(1314) {
            return;
        }
        panic!("{error}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&private, game.join("saves")).unwrap();
    let scan = fixture.discover();
    scan.measure(
        |_, stats| {
            assert!(stats.is_none());
            true
        },
        || false,
    );
    let result = fixture
        .library
        .import_external(fixture.one(), None, None, |_| {})
        .await;
    assert!(matches!(result, Err(Error::ContentChanged)));
    fixture.uncommitted().await;
    assert!(private.join("save/level.dat").is_file());
}

#[tokio::test]
async fn a_large_region_uses_bounded_buffers_and_preserves_binary_data() {
    let fixture = Fixture::new();
    let game = fixture.prism();
    let region = "saves/World/DIM1/region/r.-1.5.mca";
    put(&game, region, "");
    let bytes: Vec<u8> = (0_u8..=255).cycle().take(3 * 1024 * 1024 + 53).collect();
    fs::write(game.join(region), &bytes).unwrap();
    let (sender, events) = std::sync::mpsc::channel();
    let local = fixture
        .library
        .import_external(fixture.one(), None, Some(bytes.len() as u64), move |p| {
            sender.send(p).unwrap();
        })
        .await
        .unwrap();
    let phases: Vec<_> = events.into_iter().collect();
    for verify in [false, true] {
        let values: Vec<_> = phases
            .iter()
            .filter(|p| p.verifying == verify)
            .map(|p| p.bytes_copied)
            .collect();
        assert_eq!(values.first().copied(), Some(0));
        assert_eq!(values.last().copied(), Some(bytes.len() as u64));
        assert!(values.is_sorted());
    }
    assert_eq!(
        fs::read(fixture.library.game_dir(&local.id).join(region)).unwrap(),
        bytes
    );
}

#[tokio::test]
async fn selene_data_is_excluded_even_when_listed_by_another_launcher() {
    let fixture = Fixture::new();
    let local = fixture
        .library
        .create("Ночной мир", "1.21.4", None)
        .await
        .unwrap();
    let portable = fixture.library.game_dir(&local.id);
    let installed = fixture
        .roots
        .data
        .join("SeleneLauncher/instances/Sky/minecraft");
    let other = fixture.roots.data.join("SeleneLauncher-other");
    for folder in [&portable, &installed, &other] {
        put(folder, "saves/W/level.dat", "independent");
    }
    let profiles = serde_json::json!({"profiles":{
        "portable":{"gameDir": portable,"lastVersionId":"1.21.4"},
        "installed":{"gameDir": installed,"lastVersionId":"1.21.4"},
        "other":{"gameDir": other,"lastVersionId":"1.21.4","name":"Ночной мир"}
    }});
    put(
        &fixture.roots.minecraft(),
        "launcher_profiles.json",
        &profiles.to_string(),
    );
    let saved = fixture.library.list().await.unwrap();
    let mut scan = fixture.roots.discover(&saved).pending();
    assert_eq!(scan.instances.len(), 1);
    let available = scan.instances.pop().unwrap();
    assert_eq!(available.source.game, other);
    let copied = fixture
        .library
        .import_external(available, None, None, |_| {})
        .await
        .unwrap();
    assert_ne!(copied.name, local.name);
    let updated = fixture.library.list().await.unwrap();
    let again = fixture.roots.discover(&updated).pending();
    assert!(again.instances.is_empty());
    assert_eq!(
        fs::read_to_string(portable.join("saves/W/level.dat")).unwrap(),
        "independent"
    );
}
