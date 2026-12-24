use super::*;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    let pixels = usize::try_from(width * height * 4).unwrap();
    writer.write_image_data(&vec![128; pixels]).unwrap();
    writer.finish().unwrap();
    bytes
}

#[test]
fn a_valid_header_is_not_a_complete_skin() {
    let image = png(64, 64);
    for end in [29, 33, image.len() / 2, image.len() - 12] {
        assert!(check_skin(&image[..end]).is_err(), "accepted {end} bytes");
    }
    let mut damaged = image;
    damaged[45] ^= 1;
    assert!(check_skin(&damaged).is_err());
}

#[test]
fn a_changed_file_cannot_be_applied_as_another_skin() {
    let root = tempfile::tempdir().unwrap();
    let library = SkinLibrary::new(root.path().to_owned());
    let skin = library.add(&png(64, 32), "Test", Variant::Classic).unwrap();
    let path = library.file(&skin.id).unwrap();
    let changed = png(64, 64);
    std::fs::write(&path, &changed).unwrap();
    assert!(library.read(&skin.id).is_err());
    assert!(library.add(&png(64, 32), "New", Variant::Slim).is_err());
    assert_eq!(std::fs::read(path).unwrap(), changed);
}

#[test]
fn a_damaged_index_cannot_leave_an_unlisted_import() {
    let root = tempfile::tempdir().unwrap();
    let library = SkinLibrary::new(root.path().to_owned());
    std::fs::write(library.index_path(), b"{").unwrap();
    assert!(library.add(&png(64, 64), "Test", Variant::Classic).is_err());
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn changing_the_model_of_a_missing_skin_fails() {
    let root = tempfile::tempdir().unwrap();
    let library = SkinLibrary::new(root.path().to_owned());
    let skin = library.add(&png(64, 32), "Test", Variant::Classic).unwrap();
    std::fs::remove_file(library.file(&skin.id).unwrap()).unwrap();
    assert!(library.set_variant(&skin.id, Variant::Slim).is_err());
    assert_eq!(library.list().unwrap(), [skin]);
}

#[test]
fn accepts_only_skin_sized_pngs() {
    assert!(check_skin(&png(64, 64)).is_ok());
    assert!(check_skin(&png(64, 32)).is_ok());
    assert!(check_skin(&png(128, 128)).is_err());
    assert!(check_skin(b"GIF89a").is_err());
}

#[test]
fn forgetting_an_entry_never_recycles_the_image() {
    let root = tempfile::tempdir().unwrap();
    let library = SkinLibrary::new(root.path().to_owned());
    let bytes = png(64, 32);
    let skin = library.add(&bytes, "Test", Variant::Classic).unwrap();
    library.forget(&skin.id).unwrap();
    assert_eq!(library.list().unwrap(), []);
    assert_eq!(
        std::fs::read(library.file(&skin.id).unwrap()).unwrap(),
        bytes
    );
    assert!(library.for_upload(&skin.id).is_err());
}

#[test]
fn recycling_fails_closed_and_can_be_retried() {
    let dir = tempfile::tempdir().unwrap();
    let library = SkinLibrary::new(dir.path().to_owned());
    let bytes = png(64, 64);
    let skin = library.add(&bytes, "Test", Variant::Classic).unwrap();
    let path = library.file(&skin.id).unwrap();
    let old = library.list().unwrap();
    library
        .recycle(&skin.id, |_| {
            Err(std::io::ErrorKind::PermissionDenied.into())
        })
        .unwrap_err();
    assert_eq!(library.list().unwrap(), old);
    assert_eq!(library.read(&skin.id).unwrap(), bytes);
    library
        .recycle(&skin.id, |target| {
            assert_eq!(target, path);
            assert!(library.busy());
            std::fs::rename(target, dir.path().join("recycled.png"))
        })
        .unwrap();
    assert!(!library.busy());
    assert_eq!(library.list().unwrap(), []);
    assert_eq!(
        std::fs::read(dir.path().join("recycled.png")).unwrap(),
        bytes
    );
}

#[test]
fn removing_a_missing_or_replaced_skin_only_forgets_the_entry() {
    let dir = tempfile::tempdir().unwrap();
    let library = SkinLibrary::new(dir.path().to_owned());
    let a = library.add(&png(64, 32), "A", Variant::Classic).unwrap();
    let b = library.add(&png(64, 64), "B", Variant::Slim).unwrap();
    std::fs::remove_file(library.file(&a.id).unwrap()).unwrap();
    let replaced = library.file(&b.id).unwrap();
    std::fs::write(&replaced, b"changed").unwrap();
    for id in [&a.id, &b.id] {
        assert!(library.for_upload(id).is_err());
        library
            .recycle(id, |_| panic!("unexpected recycle"))
            .unwrap();
    }
    assert_eq!(library.list().unwrap(), []);
    assert_eq!(std::fs::read(replaced).unwrap(), b"changed");
}

#[test]
fn imports_cannot_overwrite_each_others_index_entries() {
    let dir = tempfile::tempdir().unwrap();
    let library = SkinLibrary::new(dir.path().to_owned());
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        for index in 0..8 {
            let start = &start;
            let library = &library;
            scope.spawn(move || {
                let image = png(64, if index % 2 == 0 { 32 } else { 64 });
                start.wait();
                library.add(&image, "Test", Variant::Classic).unwrap();
            });
        }
    });
    let items = library.list().unwrap();
    assert_eq!(items.len(), 2);
    for skin in items {
        assert_eq!(library.for_upload(&skin.id).unwrap().0, skin.variant);
    }
}

#[test]
fn keeps_one_copy_of_each_skin() {
    let dir = tempfile::tempdir().unwrap();
    let library = SkinLibrary::new(dir.path().to_path_buf());
    let skin = library
        .add(&png(64, 64), "Steve", Variant::Classic)
        .unwrap();
    library.add(&png(64, 32), "Old", Variant::Classic).unwrap();
    library
        .add(&png(64, 64), "Steve again", Variant::Slim)
        .unwrap();

    let skins = library.list().unwrap();
    assert_eq!(skins.len(), 2);
    assert_eq!(skins[0].name, "Steve again");

    library.set_variant(&skin.id, Variant::Classic).unwrap();
    library
        .recycle(&skin.id, |path| std::fs::remove_file(path))
        .unwrap();
    assert_eq!(library.list().unwrap().len(), 1);
    assert!(library.read(&skin.id).is_err());
    assert!(library.file("../accounts").is_err());
}
