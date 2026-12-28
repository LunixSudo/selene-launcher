//! FML used to download its own libraries into the instance. Those old links are gone.

use std::io;
use std::path::Path;

use reqwest::Client;
use sha2::{Digest, Sha256};

use super::{CATALOG, Loader, Pin, Profile, chosen};
use crate::instance::{Instance, Instances};
use crate::{Error, Result, download, fs};

pub(super) async fn cache(client: &Client, root: &Path, profile: &Profile) -> Result<()> {
    for name in &profile.files {
        let pin = CATALOG.fml.get(name).ok_or(Error::NoLoader)?;
        pin.cache(client, root, name).await?;
    }
    Ok(())
}

pub(crate) async fn prepare_fml_files(
    instance: &Instance,
    root: &Path,
    instances: &Instances,
) -> Result<()> {
    let Some(build) = instance.loader.as_ref() else {
        return Ok(());
    };
    if build.loader != Loader::Forge || super::profile(Loader::Forge, &instance.version).is_none() {
        return Ok(());
    }
    let profile = chosen(build, &instance.version)?;
    if profile.files.is_empty() {
        return Ok(());
    }

    let root = root.to_owned();
    let game = instances.checked_game_dir(&instance.id)?;
    let guard = fs::lock_directory(&game).await;
    let current = instances
        .require_created(&instance.id, instance.created_at)
        .await?;
    if current.loader != instance.loader || current.version != instance.version {
        return Err(Error::ContentChanged);
    }
    instances.check_game_path(&instance.id)?;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        for name in &profile.files {
            let pin = CATALOG.fml.get(name).ok_or(Error::NoLoader)?;
            place(&root, &game, name, pin)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| Error::io("lib", io::Error::other(e)))?
}

fn place(root: &Path, game: &Path, name: &str, pin: &Pin) -> Result<()> {
    let source = pin.relative(name)?;
    let relative = Path::new("lib").join(name);
    let target = game.join(&relative);
    fs::check_unlinked(game, &relative)?;
    match std::fs::symlink_metadata(&target) {
        Ok(meta) if meta.is_file() && !fs::is_link(&meta) && meta.len() == pin.size => {
            verify(&target, pin)?;
            return Ok(());
        }
        Ok(_) => return Err(Error::ContentChanged),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(Error::io(&target, e)),
    }
    fs::check_unlinked(root, Path::new(&source))?;
    let data = verify(&root.join(source), pin)?;
    // FML can write to lib. Give each instance its own copy and leave existing files alone.
    let staged =
        fs::stage_copy(&target, data.as_slice(), pin.size).map_err(|e| Error::io(&target, e))?;
    fs::check_unlinked(game, &relative)?;
    staged
        .persist_noclobber(&target)
        .map_err(|e| Error::io(&target, e.error))?;
    Ok(())
}

fn verify(path: &Path, pin: &Pin) -> Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let data = fs::read_limited(file, pin.size).map_err(|e| Error::io(path, e))?;
    if data.len() as u64 != pin.size || download::hex(&Sha256::digest(&data)) != pin.sha256 {
        return Err(Error::ContentChanged);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs as disk;

    #[test]
    fn only_place_the_files_needed_by_this_client() {
        let mut used = std::collections::HashSet::new();
        for (loader, games) in &CATALOG.profiles {
            for (id, profile) in games {
                assert_eq!(
                    !profile.files.is_empty(),
                    *loader == Loader::Forge
                        && matches!(id.split('.').nth(1), Some("3" | "4" | "5"))
                );
                for name in &profile.files {
                    let pin = &CATALOG.fml[name];
                    assert_eq!(
                        pin.url,
                        format!("https://files.prismlauncher.org/fmllibs/{name}")
                    );
                    assert!(fs::portable_name(name));
                    assert_eq!(pin.sha256.len(), 64);
                    assert!(pin.size > 0 && pin.size < 8 * 1024 * 1024);
                    used.insert(name.as_str());
                }
            }
        }
        assert_eq!(used.len(), CATALOG.fml.len());
        assert_eq!(used.len(), 12);
    }

    #[test]
    fn private_copies_cannot_damage_the_cache_or_replace_a_local_edit() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("libraries");
        let game = tmp.path().join("instance");
        let name = "modlib.jar";
        let pin = Pin {
            url: String::new(),
            sha256: download::hex(&Sha256::digest(b"abc")),
            size: 3,
        };
        let src = root.join(pin.relative(name).unwrap());
        disk::create_dir_all(src.parent().unwrap()).unwrap();
        disk::write(&src, b"bad").unwrap();
        assert!(place(&root, &game, name, &pin).is_err());
        assert!(!game.exists());
        disk::write(&src, b"abc").unwrap();
        assert!(place(&root, &game, "../modlib.jar", &pin).is_err());
        place(&root, &game, name, &pin).unwrap();
        place(&root, &game, name, &pin).unwrap();
        let target = game.join("lib").join(name);
        assert_eq!(disk::read(&target).unwrap(), b"abc");
        disk::write(&target, b"xyz").unwrap();
        assert!(place(&root, &game, name, &pin).is_err());
        assert_eq!(disk::read(&target).unwrap(), b"xyz");
        assert_eq!(disk::read(&src).unwrap(), b"abc");
    }
}
