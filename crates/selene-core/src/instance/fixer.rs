use std::path::Path;

use jiff::Timestamp;
use reqwest::Client;
use sha2::Sha256;

use super::{Instance, Instances};
use crate::loader::Loader;
use crate::{Error, Result, download, fs};

const GAME: &str = "1.7.2";
const FILE: &str = "legacyjavafixer-1.0.jar";

struct Fixer<'a> {
    url: &'a str,
    size: u64,
    sha256: &'a str,
}

const FIXER: Fixer<'_> = Fixer {
    url: "https://maven.minecraftforge.net/net/minecraftforge/lex/legacyjavafixer/1.0/legacyjavafixer-1.0.jar",
    size: 6245,
    sha256: "056720325ac2c5031691fc2dbf9bd175cb0bc95d9ab6583b23fbace5b25c564a",
};

#[derive(Debug, PartialEq, Eq)]
pub enum LegacyFixer {
    Ready,
    Ask,
    Conflict,
}

impl Instances {
    pub async fn legacy_java_fixer(
        &self,
        client: &Client,
        instance: &Instance,
        approved_for: Option<Timestamp>,
    ) -> Result<LegacyFixer> {
        FIXER.prepare(client, self, instance, approved_for).await
    }
}

impl Fixer<'_> {
    async fn prepare(
        &self,
        client: &Client,
        instances: &Instances,
        instance: &Instance,
        approved_for: Option<Timestamp>,
    ) -> Result<LegacyFixer> {
        if instance.version != GAME
            || instance.loader.as_ref().map(|l| l.loader) != Some(Loader::Forge)
        {
            return Ok(LegacyFixer::Ready);
        }

        let _guard = instances.writer(&instance.id).await?;
        let current = instances
            .require_created(&instance.id, instance.created_at)
            .await?;
        if current.version != instance.version || current.loader != instance.loader {
            return Err(Error::ContentChanged);
        }

        // Forge also loads mods from this subfolder. Keep the fix here so it stays out of
        // the way if the player switches to a newer version.
        let relative = Path::new(&instance.id).join(super::GAME_DIR).join("mods");
        let folder = relative.join(GAME);
        fs::check_unlinked(&instances.root, &folder)?;
        let mods = instances.root.join(relative);
        let state = self.find(&mods).await?;
        if state != LegacyFixer::Ask || approved_for != Some(current.created_at) {
            return Ok(state);
        }

        let destination = instances.root.join(&folder);
        tokio::fs::create_dir_all(&destination)
            .await
            .map_err(|e| Error::io(&destination, e))?;
        fs::check_unlinked(&instances.root, &folder)?;
        let target = destination.join(FILE);
        let downloaded = fs::stage_file(&target, ".part")
            .map_err(|e| Error::io(&target, e))?
            .into_temp_path();
        download::Artifact::exact(&downloaded, self.size, self.sha256)
            .fetch::<Sha256>(client, &[self.url.to_owned()], |_| {})
            .await?;

        // Someone could have dropped in a copy while we were downloading.
        fs::check_unlinked(&instances.root, &folder)?;
        let state = self.find(&mods).await?;
        if state != LegacyFixer::Ask {
            return Ok(state);
        }
        downloaded
            .persist_noclobber(&target)
            .map_err(|e| Error::io(&target, e.error))?;
        Ok(LegacyFixer::Ready)
    }

    async fn find(&self, mods: &Path) -> Result<LegacyFixer> {
        let mut state = LegacyFixer::Ask;
        for dir in [mods.to_owned(), mods.join(GAME)] {
            let mut entries = match tokio::fs::read_dir(&dir).await {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(Error::io(&dir, e)),
            };
            while let Some(entry) = entries.next_entry().await.map_err(|e| Error::io(&dir, e))? {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                let enabled_name = name.strip_suffix(".disabled").unwrap_or(&name);
                if !matches!(
                    Path::new(enabled_name)
                        .extension()
                        .and_then(|ext| ext.to_str()),
                    Some("jar" | "zip")
                ) {
                    continue;
                }

                let path = entry.path();
                let metadata = tokio::fs::symlink_metadata(&path)
                    .await
                    .map_err(|e| Error::io(&path, e))?;
                let named = name
                    .replace(['-', '_', ' '], "")
                    .contains("legacyjavafixer");
                let matches = metadata.is_file()
                    && !fs::is_link(&metadata)
                    && metadata.len() == self.size
                    && download::matches_sha256(&path, self.size, self.sha256).await?;
                if matches && enabled_name == name {
                    if state == LegacyFixer::Ready {
                        return Ok(LegacyFixer::Conflict);
                    }
                    state = LegacyFixer::Ready;
                } else if matches || named {
                    return Ok(LegacyFixer::Conflict);
                }
            }
        }
        Ok(state)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::loader::{Loader, LoaderVersion};
    use crate::test_http::serve;

    async fn instance(root: &Path) -> (Instances, Instance) {
        let instances = Instances::new(root);
        let loader = LoaderVersion {
            loader: Loader::Forge,
            version: "10.12.2.1161-mc172".into(),
        };
        let game = instances
            .create("Old World", GAME, Some(loader))
            .await
            .unwrap();
        (instances, game)
    }

    fn fixture(url: &str) -> Fixer<'_> {
        Fixer {
            url,
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        }
    }

    #[tokio::test]
    async fn only_installs_after_approval_for_this_instance() {
        let dir = tempfile::tempdir().unwrap();
        let (instances, game) = instance(dir.path()).await;
        let mods = instances.game_dir(&game.id).join("mods");
        let target = mods.join(GAME).join(FILE);
        let client = Client::builder().no_proxy().build().unwrap();
        let server = serve(&[("/fix.jar", b"abc")]).await;
        let url = format!("{server}/fix.jar");
        let jar = fixture(&url);
        for approved in [None, Some(Timestamp::UNIX_EPOCH)] {
            assert_eq!(
                jar.prepare(&client, &instances, &game, approved)
                    .await
                    .unwrap(),
                LegacyFixer::Ask
            );
            assert!(!target.exists());
        }
        let install = || jar.prepare(&client, &instances, &game, Some(game.created_at));
        let (a, b) = tokio::join!(install(), install());
        assert_eq!(a.unwrap(), LegacyFixer::Ready);
        assert_eq!(b.unwrap(), LegacyFixer::Ready);
        assert_eq!(fs::read(&target).unwrap(), b"abc");
        assert!(!mods.join(FILE).exists());
        assert_eq!(fs::read_dir(mods.join(GAME)).unwrap().count(), 1);
        assert_eq!(
            jar.prepare(&client, &instances, &game, None).await.unwrap(),
            LegacyFixer::Ready
        );
    }

    #[tokio::test]
    async fn leaves_existing_and_disabled_copies_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (instances, game) = instance(dir.path()).await;
        let client = Client::new();
        let mods = instances.game_dir(&game.id).join("mods");
        fs::create_dir_all(&mods).unwrap();
        let jar = fixture("unused");
        for (file, bytes, want) in [
            ("Different Name.jar", b"abc", LegacyFixer::Ready),
            (
                "LegacyJavaFixer.jar.disabled",
                b"abc",
                LegacyFixer::Conflict,
            ),
            ("legacyjavafixer-1.0.jar", b"xyz", LegacyFixer::Conflict),
            (
                "1.7.2/legacyjavafixer-1.0.jar",
                b"xyz",
                LegacyFixer::Conflict,
            ),
        ] {
            let path = mods.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            assert_eq!(
                jar.prepare(&client, &instances, &game, Some(game.created_at))
                    .await
                    .unwrap(),
                want
            );
            assert_eq!(fs::read(&path).unwrap(), bytes);
            fs::remove_file(path).unwrap();
        }
    }

    #[tokio::test]
    async fn never_keeps_a_failed_download() {
        let dir = tempfile::tempdir().unwrap();
        let (instances, game) = instance(dir.path()).await;
        let client = Client::builder().no_proxy().build().unwrap();
        let server = serve(&[("/bad.jar", b"xyz")]).await;
        let result = fixture(&format!("{server}/bad.jar"))
            .prepare(&client, &instances, &game, Some(game.created_at))
            .await;
        assert!(result.is_err());
        let target = instances.game_dir(&game.id).join("mods").join(GAME);
        assert!(!target.exists() || fs::read_dir(target).unwrap().next().is_none());
    }

    #[tokio::test]
    async fn stale_approval_cannot_install_in_a_reused_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (instances, mut game) = instance(dir.path()).await;
        let client = Client::new();
        let stale = game.created_at;
        game.created_at = Timestamp::UNIX_EPOCH;
        assert!(matches!(
            fixture("unused")
                .prepare(&client, &instances, &game, Some(game.created_at))
                .await,
            Err(Error::UnknownInstance(_))
        ));
        game.created_at = stale;
        game.loader.as_mut().unwrap().version = "another-build".into();
        assert!(matches!(
            fixture("unused")
                .prepare(&client, &instances, &game, Some(stale))
                .await,
            Err(Error::ContentChanged)
        ));
        assert!(
            !instances
                .game_dir(&game.id)
                .join("mods")
                .join(GAME)
                .exists()
        );
    }

    #[tokio::test]
    async fn checks_both_mod_folders_before_installing() {
        let dir = tempfile::tempdir().unwrap();
        let (instances, game) = instance(dir.path()).await;
        let mods = instances.game_dir(&game.id).join("mods");
        fs::create_dir_all(mods.join(GAME)).unwrap();
        fs::write(mods.join("custom.jar"), b"abc").unwrap();
        fs::write(mods.join(GAME).join("old.ZIP"), b"abc").unwrap();
        let result = fixture("unused")
            .prepare(&Client::new(), &instances, &game, Some(game.created_at))
            .await;
        assert_eq!(result.unwrap(), LegacyFixer::Conflict);
        assert!(!mods.join(GAME).join(FILE).exists());
    }

    #[cfg(any(unix, windows))]
    #[tokio::test]
    async fn never_follows_a_linked_mod_folder() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let (instances, game) = instance(dir.path()).await;
        let mods = instances.game_dir(&game.id).join("mods");
        fs::create_dir_all(&mods).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), mods.join(GAME)).unwrap();
        #[cfg(windows)]
        if let Err(e) = std::os::windows::fs::symlink_dir(outside.path(), mods.join(GAME)) {
            if e.raw_os_error() == Some(1314) {
                return;
            }
            panic!("{e}");
        }
        let result = fixture("unused")
            .prepare(&Client::new(), &instances, &game, Some(game.created_at))
            .await;
        assert!(matches!(result, Err(Error::Io { .. })));
        assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
    }

    #[tokio::test]
    async fn no_fixer_for_other_loaders_or_versions() {
        let dir = tempfile::tempdir().unwrap();
        let (instances, mut game) = instance(dir.path()).await;
        game.version = "1.7.10".into();
        let client = Client::new();
        assert_eq!(
            instances
                .legacy_java_fixer(&client, &game, None)
                .await
                .unwrap(),
            LegacyFixer::Ready
        );
        game.version = GAME.into();
        game.loader = None;
        assert_eq!(
            instances
                .legacy_java_fixer(&client, &game, None)
                .await
                .unwrap(),
            LegacyFixer::Ready
        );
    }
}
