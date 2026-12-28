use std::io;
use std::path::Path;

use reqwest::Client;
use sha2::{Digest, Sha256};

use super::{Loader, Pin};
use crate::version::{Argument, Arguments, VersionInfo};
use crate::{Error, Result, archive, download, fs};

const JAR: &str = "lwjgl-openal-3.4.3-mojang-natives-windows.jar";
const DLL: &str = "OpenAL64.dll";
const SIZE: u64 = 2_026_488;
const HASH: &str = "d0181143a9c3e7f75bf7635d8c0c1b06a7345e0b6d580e2ca5cd7dd01e79467b";

fn needed(loader: Loader, game: &str, windows_x64: bool) -> bool {
    windows_x64 && loader == Loader::Forge && game == "1.6.1"
}

fn reloads_during_startup(loader: Loader, game: &VersionInfo) -> bool {
    if game.asset_index.id != "legacy" || game.kind != crate::manifest::VersionKind::Release {
        return false;
    }
    match (loader, game.id.as_str()) {
        (Loader::ModLoader, "1.6.1" | "1.6.2") => {
            game.main_class == "net.minecraft.client.main.Main"
        }
        (Loader::LiteLoader, "1.6.2" | "1.6.4") | (Loader::Forge, "1.6.2") => {
            game.main_class == "net.minecraft.launchwrapper.Launch"
        }
        _ => false,
    }
}

fn forge_17_args(game: &VersionInfo) -> Option<Arguments> {
    if !matches!(game.id.as_str(), "1.7.2" | "1.7.10")
        || game.kind != crate::manifest::VersionKind::Release
        || game.main_class != "net.minecraft.launchwrapper.Launch"
        || game.arguments.is_some()
        || !game
            .libraries
            .iter()
            .any(|lib| lib.name == "org.apache.logging.log4j:log4j-core:2.0-beta9-fixed")
    {
        return None;
    }
    let mut args = Arguments::legacy(game.minecraft_arguments.as_deref()?);
    if !args.game.windows(2).any(|pair| {
        matches!(pair, [Argument::Plain(key), Argument::Plain(name)]
        if key == "--tweakClass" && name == "cpw.mods.fml.common.launcher.FMLTweaker")
    }) {
        return None;
    }
    // FML needs to stay first. It picks the game's main class.
    args.game.extend(
        ["--tweakClass", "io.github.lunixsudo.selene.ForgeSound"]
            .map(|s| Argument::Plain(s.into())),
    );
    Some(args)
}

pub(crate) async fn prepare_legacy_audio(
    client: &Client,
    root: &Path,
    loader: Loader,
    game: &mut VersionInfo,
) -> Result<()> {
    if reloads_during_startup(loader, game) {
        let args = game.arguments.as_mut().ok_or(Error::NoLoader)?;
        let helper = super::classic_client(root, Some(loader)).await?;
        game.libraries.insert(0, helper);
        let main = std::mem::replace(
            &mut game.main_class,
            "io.github.lunixsudo.selene.SoundReload".into(),
        );
        args.game.insert(0, Argument::Plain(main));
    } else if loader == Loader::Forge
        && let Some(args) = forge_17_args(game)
    {
        let helper = super::classic_client(root, Some(loader)).await?;
        game.libraries.insert(0, helper);
        game.arguments = Some(args);
    }
    // Forge 1.6.1 can crash on the second call to alcCreateContext on Windows.
    // Other profiles keep their original natives directory.
    if !needed(loader, &game.id, cfg!(all(windows, target_arch = "x86_64"))) {
        return Ok(());
    }

    let pin = Pin {
        url: format!("https://libraries.minecraft.net/org/lwjgl/lwjgl-openal/3.4.3-mojang/{JAR}"),
        size: 1_005_351,
        sha256: "2573a5be40f860eaf4ff6b1b154171d755b22800f699c1dadca242d095e14e75".into(),
    };
    let relative = pin.relative(DLL)?;
    let (folder, _) = relative.rsplit_once('/').ok_or(Error::NoLoader)?;
    let args = game.arguments.as_mut().ok_or(Error::NoLoader)?;
    set_path(&mut args.jvm, folder)?;

    let target = root.join(&relative);
    let _guard = fs::lock_directory(&target).await;
    fs::check_unlinked(root, Path::new(&relative))?;
    if tokio::fs::try_exists(&target)
        .await
        .map_err(|e| Error::io(&target, e))?
        && download::matches_sha256(&target, SIZE, HASH).await?
    {
        return Ok(());
    }

    let jar = root.join(pin.cache(client, root, JAR).await?);
    let bytes = tokio::task::spawn_blocking(move || read_native(&jar))
        .await
        .map_err(|e| Error::io(JAR, io::Error::other(e)))??;
    fs::check_unlinked(root, Path::new(&relative))?;
    fs::write_atomic(&target, &bytes).await
}

fn set_path(args: &mut [Argument], folder: &str) -> Result<()> {
    for arg in args {
        if let Argument::Plain(value) = arg
            && value == "-Djava.library.path=${natives_directory}"
        {
            *value = format!(
                "-Djava.library.path=${{library_directory}}/{folder}${{classpath_separator}}${{natives_directory}}"
            );
            return Ok(());
        }
    }
    Err(Error::NoLoader)
}

fn read_native(path: &Path) -> Result<Vec<u8>> {
    let mut jar = archive::open(path)?;
    // LWJGL 2 looks for OpenAL64.dll. Mojang's newer JAR calls it OpenAL.dll.
    let entry = jar
        .by_name("windows/x64/org/lwjgl/openal/OpenAL.dll")
        .map_err(|_| Error::InvalidArchive)?;
    if entry.is_symlink() || entry.size() != SIZE {
        return Err(Error::InvalidArchive);
    }
    let bytes = fs::read_limited(entry, SIZE).map_err(|e| Error::io(path, e))?;
    if bytes.len() as u64 != SIZE || download::hex(&Sha256::digest(&bytes)) != HASH {
        return Err(Error::ContentChanged);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::Arguments;

    #[test]
    fn rejects_a_native_with_the_right_name_and_size_but_wrong_contents() {
        use std::io::Read;
        use zip::write::SimpleFileOptions;

        let dir = tempfile::tempdir().unwrap();
        let jar = dir.path().join(JAR);
        let mut archive = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        archive
            .start_file(
                "windows/x64/org/lwjgl/openal/OpenAL.dll",
                SimpleFileOptions::default(),
            )
            .unwrap();
        io::copy(&mut io::repeat(0).take(SIZE), &mut archive).unwrap();
        archive.finish().unwrap();
        assert!(matches!(read_native(&jar), Err(Error::ContentChanged)));
    }

    #[test]
    fn only_forge_1_6_1_needs_a_separate_openal_on_windows_x64() {
        assert!(needed(Loader::Forge, "1.6.1", true));
        assert!(!needed(Loader::Forge, "1.6.1", false));
        for other in ["1.5.2", "1.6.2", "1.6.4", "1.7.2"] {
            assert!(!needed(Loader::Forge, other, true));
        }
        for other in [Loader::ModLoader, Loader::Ornithe, Loader::LegacyFabric] {
            assert!(!needed(other, "1.6.1", true));
        }
    }

    #[test]
    fn keeps_the_game_natives_for_lwjgl_and_input() {
        let mut args = Arguments::legacy("--username ${auth_player_name}");
        set_path(&mut args.jvm, "selene-classic/verified").unwrap();
        assert_eq!(args.jvm.len(), 3);
        assert!(matches!(
            &args.jvm[0],
            Argument::Plain(s) if s == "-Djava.library.path=${library_directory}/selene-classic/verified${classpath_separator}${natives_directory}"
        ));
        assert!(matches!(&args.jvm[1], Argument::Plain(s) if s == "-cp"));
        assert!(matches!(&args.jvm[2], Argument::Plain(s) if s == "${classpath}"));
        assert!(set_path(&mut [], "test").is_err());
    }
}
