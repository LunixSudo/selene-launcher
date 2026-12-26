use super::*;
use std::fs;

const MOD: ContentKind = ContentKind::Mod;

fn setup(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let game = tempfile::tempdir().unwrap();
    let dir = mods_dir(game.path());
    fs::create_dir(&dir).unwrap();
    for (name, data) in files {
        fs::write(dir.join(name), data).unwrap();
    }
    game
}

fn client() -> Client {
    Client::builder().no_proxy().build().unwrap()
}

fn remote(base: &str, name: &str, bytes: &[u8]) -> RemoteFile {
    RemoteFile {
        url: format!("{base}/{name}"),
        file_name: name.to_owned(),
        sha1: download::sha1_bytes(bytes),
        size: bytes.len() as u64,
    }
}

#[tokio::test]
async fn late_name_conflicts_roll_back_updates_and_disabled_mods() {
    let game = setup(&[
        ("a.jar", b"a"),
        ("b.jar", b"b"),
        ("c.jar", b"c"),
        ("z.jar", b"not ours"),
    ]);
    let dir = mods_dir(game.path());
    let base = crate::test_http::serve(&[("/d.jar", b"1"), ("/z.jar", b"2")]).await;
    let files = list(game.path(), MOD).await.unwrap();
    let swaps = [
        (files[0].clone(), remote(&base, "d.jar", b"1")),
        (files[1].clone(), remote(&base, "z.jar", b"2")),
    ];
    let result =
        replace_and_disable(&client(), game.path(), MOD, &swaps, [&files[2]], |_| {}).await;
    assert!(matches!(result, Err(Error::ContentChanged)));
    assert_eq!(list(game.path(), MOD).await.unwrap(), files);
    assert_eq!(dir.read_dir().unwrap().count(), files.len());
}

#[tokio::test]
async fn swapping_names_preserves_the_activation_of_each_source() {
    let game = setup(&[("a.jar", b"a"), ("b.jar.disabled", b"b")]);
    let dir = mods_dir(game.path());
    let base = crate::test_http::serve(&[("/b.jar", b"1"), ("/a.jar", b"2")]).await;
    let files = list(game.path(), MOD).await.unwrap();
    let swaps = [
        (files[0].clone(), remote(&base, "b.jar", b"1")),
        (files[1].clone(), remote(&base, "a.jar", b"2")),
    ];
    replace_all(&client(), game.path(), MOD, &swaps, |_| {})
        .await
        .unwrap();
    assert_eq!(fs::read(dir.join("b.jar")).unwrap(), b"1");
    assert_eq!(fs::read(dir.join("a.jar.disabled")).unwrap(), b"2");
    assert_eq!(dir.read_dir().unwrap().count(), 2);
}

#[tokio::test]
async fn a_toggle_conflict_restores_previously_active_twins() {
    let game = setup(&[("a.jar", b"a"), ("b.jar", b"b"), ("b.jar.disabled", b"c")]);
    let before = list(game.path(), MOD).await.unwrap();
    let result = set_enabled_many(
        game.path(),
        MOD,
        [("a.jar", false), ("b.jar.disabled", true)],
    )
    .await;
    assert!(matches!(result, Err(Error::ContentChanged)));
    assert_eq!(list(game.path(), MOD).await.unwrap(), before);
}

#[tokio::test]
async fn cancelling_an_update_removes_the_entire_staging_directory() {
    use std::time::Duration;
    use tokio::net::TcpListener;
    let game = setup(&[("a.jar", b"a"), ("b.jar", b"b")]);
    let dir = mods_dir(game.path());
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slow = format!("http://{}", server.local_addr().unwrap());
    let base = crate::test_http::serve(&[("/a.jar", b"new")]).await;
    let before = list(game.path(), MOD).await.unwrap();
    let swaps = [
        (before[0].clone(), remote(&base, "a.jar", b"new")),
        (before[1].clone(), remote(&slow, "b.jar", b"new")),
    ];
    let path = game.path().to_owned();
    let (progress, mut receive) = tokio::sync::mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        replace_all(&client(), &path, MOD, &swaps, |p| {
            let _ = progress.send(p);
        })
        .await
    });
    let event = tokio::time::timeout(Duration::from_secs(5), receive.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.files_done, 1);
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert_eq!(list(game.path(), MOD).await.unwrap(), before);
    assert_eq!(dir.read_dir().unwrap().count(), before.len());
}

#[tokio::test]
async fn incomplete_install_does_not_leave_unrequested_dependencies() {
    for data in [b"oops".as_slice(), b"wrong"] {
        let game = setup(&[]);
        let base = crate::test_http::serve(&[("/dep.jar", b"new"), ("/pack.zip", data)]).await;
        let pack = remote(&base, "pack.zip", b"good");
        let same_size = data.len() as u64 == pack.size;
        let files = [
            (MOD, remote(&base, "dep.jar", b"new")),
            (ContentKind::ResourcePack, pack),
        ];
        let result = install_batch(&client(), game.path(), None, &files, None, |_| {}).await;
        if same_size {
            assert!(matches!(result, Err(Error::ChecksumMismatch { .. })));
        } else {
            assert!(matches!(result, Err(Error::NotTheFile { .. })));
        }
        assert!(!mods_dir(game.path()).join("dep.jar").exists());
        assert!(!game.path().join("resourcepacks/pack.zip").exists());
    }
}

#[tokio::test]
async fn new_installs_reuse_exact_matches_and_preserve_unrelated_files() {
    let game = setup(&[("a.jar", b"player")]);
    let dir = mods_dir(game.path());
    let base = crate::test_http::serve(&[("/a.jar", b"other"), ("/dep.jar", b"dep")]).await;
    let files = [
        (MOD, remote(&base, "a.jar", b"other")),
        (MOD, remote(&base, "dep.jar", b"dep")),
    ];
    assert!(
        install_batch(&client(), game.path(), None, &files, None, |_| {})
            .await
            .is_err()
    );
    assert_eq!(fs::read(dir.join("a.jar")).unwrap(), b"player");
    assert!(!dir.join("dep.jar").exists());
    let retry = [
        (MOD, remote("unused", "a.jar", b"player")),
        (MOD, remote(&base, "dep.jar", b"dep")),
    ];
    install_batch(&client(), game.path(), None, &retry, None, |_| {})
        .await
        .unwrap();
    assert_eq!(fs::read(dir.join("dep.jar")).unwrap(), b"dep");
    assert_eq!(fs::read(dir.join("a.jar")).unwrap(), b"player");
    assert_eq!(dir.read_dir().unwrap().count(), 2);
}

#[tokio::test]
async fn mixed_install_places_the_pack_in_the_world_and_the_mod_in_the_instance() {
    let game = setup(&[]);
    let world = game.path().join("saves/World");
    fs::create_dir_all(&world).unwrap();
    let base = crate::test_http::serve(&[("/mod.jar", b"mod"), ("/data.zip", b"pack")]).await;
    let files = [
        (MOD, remote(&base, "mod.jar", b"mod")),
        (ContentKind::DataPack, remote(&base, "data.zip", b"pack")),
    ];
    install_batch(&client(), game.path(), Some(&world), &files, None, |_| {})
        .await
        .unwrap();
    assert_eq!(
        fs::read(mods_dir(game.path()).join("mod.jar")).unwrap(),
        b"mod"
    );
    assert_eq!(fs::read(world.join("datapacks/data.zip")).unwrap(), b"pack");
    assert!(!world.join("mods").exists());
    assert!(!game.path().join("datapacks").exists());
}

#[tokio::test]
async fn recycling_refuses_a_later_file_with_the_same_name() {
    let game = setup(&[("a.jar", b"one")]);
    let path = mods_dir(game.path()).join("a.jar");
    let listed = list(game.path(), MOD).await.unwrap();
    let file = FileRef::from(&listed[0]);
    fs::write(&path, b"two").unwrap();
    let result = remove(game.path(), MOD, file, |_| panic!("unexpected recycle")).await;
    assert!(matches!(result, Err(Error::ContentChanged)));
    assert_eq!(fs::read(path).unwrap(), b"two");
}

#[tokio::test]
async fn a_failed_recycle_does_not_fall_back_to_permanent_deletion() {
    let game = setup(&[("a.jar", b"one")]);
    let path = mods_dir(game.path()).join("a.jar");
    let file = FileRef::from(&list(game.path(), MOD).await.unwrap()[0]);
    let result = remove(game.path(), MOD, file, |_| {
        Err(std::io::ErrorKind::PermissionDenied.into())
    })
    .await;
    assert!(matches!(result, Err(Error::Io { .. })));
    assert_eq!(fs::read(path).unwrap(), b"one");
}

#[tokio::test]
async fn ignores_directories_with_mod_extensions() {
    let game = setup(&[("readable.jar", b"mod")]);
    let dir = mods_dir(game.path());
    fs::create_dir(dir.join("directory.jar")).unwrap();
    fs::create_dir(dir.join("directory.jar.disabled")).unwrap();
    let files = list(game.path(), MOD).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file_name, "readable.jar");
    assert!(
        set_enabled(game.path(), MOD, "directory.jar", false)
            .await
            .is_err()
    );
    assert!(dir.join("directory.jar").is_dir());
}

#[tokio::test]
async fn toggling_never_overwrites_another_copy() {
    for enabled in [false, true] {
        let game = setup(&[("old.jar", b"on"), ("old.jar.disabled", b"off")]);
        let dir = mods_dir(game.path());
        assert!(
            set_enabled(game.path(), MOD, "old.jar", enabled)
                .await
                .is_err()
        );
        assert_eq!(fs::read(dir.join("old.jar")).unwrap(), b"on");
        assert_eq!(fs::read(dir.join("old.jar.disabled")).unwrap(), b"off");
    }
}

#[tokio::test]
async fn update_never_overwrites_an_unrelated_destination() {
    let base = crate::test_http::serve(&[("/next.jar", b"next")]).await;
    for name in ["next.jar", "next.jar.disabled"] {
        let game = setup(&[("a.jar", b"previous"), (name, b"other")]);
        let dir = mods_dir(game.path());
        let files = list(game.path(), MOD).await.unwrap();
        let update = remote(&base, "next.jar", b"next");
        assert!(
            replace(&client(), game.path(), MOD, &files[0], &update)
                .await
                .is_err()
        );
        assert_eq!(fs::read(dir.join(name)).unwrap(), b"other");
        assert_eq!(fs::read(dir.join("a.jar")).unwrap(), b"previous");
        assert_eq!(dir.read_dir().unwrap().count(), 2);
    }
}

#[tokio::test]
async fn failed_batch_with_reused_names_keeps_all_originals() {
    let game = setup(&[
        ("a.jar", b"previous"),
        ("b.jar.disabled", b"off"),
        ("c.jar", b"old"),
    ]);
    let dir = mods_dir(game.path());
    let base =
        crate::test_http::serve(&[("/a.jar", b"new"), ("/b.jar", b"new"), ("/c.jar", b"bad")])
            .await;
    let swaps: Vec<_> = list(game.path(), MOD)
        .await
        .unwrap()
        .into_iter()
        .zip(["a.jar", "b.jar", "c.jar"].map(|name| remote(&base, name, b"new")))
        .collect();
    let result = replace_all(&client(), game.path(), MOD, &swaps, |_| {}).await;
    assert!(matches!(result, Err(Error::ChecksumMismatch { .. })));
    assert_eq!(fs::read(dir.join("a.jar")).unwrap(), b"previous");
    assert_eq!(fs::read(dir.join("b.jar.disabled")).unwrap(), b"off");
    assert_eq!(fs::read(dir.join("c.jar")).unwrap(), b"old");
    assert_eq!(dir.read_dir().unwrap().count(), 3);
}

#[tokio::test]
async fn updates_recheck_the_originals_after_downloading() {
    let game = setup(&[("a.jar", b"before")]);
    let dir = mods_dir(game.path());
    let base = crate::test_http::serve(&[("/next.jar", b"new")]).await;
    let old = list(game.path(), MOD).await.unwrap().remove(0);
    let swaps = [(old, remote(&base, "next.jar", b"new"))];
    let result = replace_all(&client(), game.path(), MOD, &swaps, |_| {
        fs::write(dir.join("a.jar"), b"player edit").unwrap();
    })
    .await;
    assert!(result.is_err());
    assert_eq!(fs::read(dir.join("a.jar")).unwrap(), b"player edit");
    assert_eq!(dir.read_dir().unwrap().count(), 1);
}

#[tokio::test]
async fn updates_merge_identical_files_and_preserve_activation() {
    let base = crate::test_http::serve(&[("/new.jar", b"new")]).await;
    for enabled in [true, false] {
        let second = if enabled { "b.jar" } else { "b.jar.disabled" };
        let game = setup(&[("a.jar.disabled", b"older"), (second, b"old")]);
        let dir = mods_dir(game.path());
        let swaps: Vec<_> = list(game.path(), MOD)
            .await
            .unwrap()
            .into_iter()
            .map(|file| (file, remote(&base, "new.jar", b"new")))
            .collect();
        replace_all(&client(), game.path(), MOD, &swaps, |progress| {
            assert_eq!(progress.files_total, 1);
        })
        .await
        .unwrap();
        let name = if enabled {
            "new.jar"
        } else {
            "new.jar.disabled"
        };
        assert_eq!(fs::read(dir.join(name)).unwrap(), b"new");
        assert_eq!(dir.read_dir().unwrap().count(), 1);
    }
}

#[tokio::test]
async fn updates_reject_conflicting_files_with_one_name() {
    let base = crate::test_http::serve(&[("/new.jar", b"new")]).await;
    let game = setup(&[("a.jar", b"a"), ("b.jar", b"b")]);
    let dir = mods_dir(game.path());
    let swaps: Vec<_> = list(game.path(), MOD)
        .await
        .unwrap()
        .into_iter()
        .zip([b"new", b"alt"].map(|data| remote(&base, "new.jar", data)))
        .collect();
    assert!(
        replace_all(&client(), game.path(), MOD, &swaps, |_| {})
            .await
            .is_err()
    );
    assert_eq!(fs::read(dir.join("a.jar")).unwrap(), b"a");
    assert_eq!(fs::read(dir.join("b.jar")).unwrap(), b"b");
    assert_eq!(dir.read_dir().unwrap().count(), 2);
}
