use selene_core::instance::Instances;

#[tokio::test]
async fn saving_memory_keeps_a_concurrent_rename() {
    let dir = tempfile::tempdir().unwrap();
    let instances = Instances::new(dir.path());
    let original = instances.create("Original", "1.21.4", None).await.unwrap();
    let id = &original.id;
    let second = instances.clone();
    let (card, memory, java, start, time) = tokio::join!(
        instances.update_card(
            id,
            original.created_at,
            " Renamed ",
            None,
            None,
            Some(" Group ".into())
        ),
        second.set_memory(id, original.created_at, Some(3072), 8192),
        instances.set_launch_options(
            id,
            original.created_at,
            false,
            " -Xlog:gc ",
            Some("custom-java".into())
        ),
        second.record_start(id, "1.21.4".into(), "2026-12-17T14:00:00Z".parse().unwrap()),
        instances.add_play_time(id, 95),
    );
    card.unwrap();
    memory.unwrap();
    java.unwrap();
    start.unwrap();
    time.unwrap();
    let current = Instances::new(dir.path()).require(id).await.unwrap();
    assert_eq!(current.max_memory_mb, Some(3072));
    assert_eq!(current.name, "Renamed");
    assert_eq!(current.group.as_deref(), Some("Group"));
    assert_eq!(current.java_args, "-Xlog:gc");
    assert!(!current.auto_java_args);
    assert_eq!(
        current.java_path.unwrap(),
        std::path::Path::new("custom-java")
    );
    assert_eq!(current.play_seconds, 95);
    assert_eq!(current.game_launches["2026-12"]["1.21.4"], 1);
}

#[tokio::test]
async fn concurrent_game_sessions_do_not_lose_play_time() {
    let dir = tempfile::tempdir().unwrap();
    let instances = Instances::new(dir.path());
    let original = instances.create("Test", "1.21.4", None).await.unwrap();
    let id = &original.id;
    let (a, b, c) = tokio::join!(
        instances.add_play_time(id, 20),
        instances.add_play_time(id, 31),
        instances.add_play_time(id, 42),
    );
    a.unwrap();
    b.unwrap();
    c.unwrap();
    assert_eq!(instances.require(id).await.unwrap().play_seconds, 93);
}

#[tokio::test]
async fn delayed_edits_cannot_touch_a_new_instance_in_the_same_folder() {
    let dir = tempfile::tempdir().unwrap();
    let instances = Instances::new(dir.path());
    let old = instances.create("Test", "1.21.4", None).await.unwrap();
    let id = &old.id;
    instances
        .recycle(id, old.created_at, |path| std::fs::remove_dir_all(path))
        .await
        .unwrap();
    let current = instances.create("Test", "1.21.5", None).await.unwrap();
    assert_eq!(current.id, old.id);
    assert_ne!(current.created_at, old.created_at);

    let results = [
        instances
            .update_card(id, old.created_at, "Old", None, None, None)
            .await,
        instances
            .set_memory(id, old.created_at, Some(4096), 8192)
            .await,
        instances
            .set_launch_options(id, old.created_at, false, "-Xlog:gc", None)
            .await,
        instances.duplicate(id, old.created_at, "Old copy").await,
    ];
    for result in results {
        assert!(matches!(
            result,
            Err(selene_core::Error::UnknownInstance(_))
        ));
    }
    let saved = instances.require(id).await.unwrap();
    assert_eq!(saved.name, current.name);
    assert_eq!(saved.max_memory_mb, current.max_memory_mb);
    assert_eq!(saved.java_args, current.java_args);
    assert_eq!(instances.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_delayed_edit_cannot_recreate_a_deleted_instance() {
    let dir = tempfile::tempdir().unwrap();
    let instances = Instances::new(dir.path());
    let original = instances.create("Test", "1.21.4", None).await.unwrap();
    let id = original.id;
    let (deleted, edit) = tokio::join!(
        instances.recycle(&id, original.created_at, |path| std::fs::remove_dir_all(
            path
        )),
        instances.add_play_time(&id, 60)
    );
    deleted.unwrap();
    assert!(edit.is_err());
    assert!(!dir.path().join(id).exists());
}
