//! Downloads the game, assets and Java runtime for the selected version into one directory.
//!
//! ```sh
//! cargo run -p selene-core --example prepare -- 1.21.10 ./game fabric
//! ```
//!
//! Optionally pass `fabric`, `quilt`, `forge` or `neoforge`. Append `:version` to pin the loader.

use std::time::Instant;

use selene_core::download::Progress;
use selene_core::game::{self, GameDirs, Stage};
use selene_core::http;
use selene_core::loader::{self, Loader, LoaderVersion};
use selene_core::manifest::VersionManifest;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let version_id = args.next().unwrap_or_else(|| "release".into());
    if matches!(version_id.as_str(), "-h" | "--help") {
        println!(
            "prepare [release|GAME_VERSION] [DIRECTORY] [fabric|quilt|forge|neoforge][:LOADER_VERSION]"
        );
        return Ok(());
    }
    let dirs = GameDirs::new(args.next().unwrap_or_else(|| "game".into()));
    let loader_arg = args.next();
    if args.next().is_some() {
        return Err("unexpected arguments, see prepare --help".into());
    }

    let started = Instant::now();
    let client = http::client()?;
    let manifest = VersionManifest::fetch(&client).await?;
    let id = if version_id == "release" {
        manifest.latest.release.clone()
    } else {
        version_id
    };
    let entry = manifest
        .get(&id)
        .ok_or_else(|| format!("unknown Minecraft version {id}"))?;

    let loader = match loader_arg {
        Some(arg) => Some(pick_loader(&client, &dirs, &arg, &id).await?),
        None => None,
    };

    let installed =
        game::install(&client, &dirs, entry, loader.as_ref(), None, print_progress).await?;
    println!(
        "\n{} with Java at {}",
        installed.version.id,
        installed.java.display()
    );
    println!("done in {:.1?}", started.elapsed());
    Ok(())
}

async fn pick_loader(
    client: &reqwest::Client,
    dirs: &GameDirs,
    arg: &str,
    game_version: &str,
) -> Result<LoaderVersion> {
    let (name, version) = arg.split_once(':').unwrap_or((arg, ""));
    let loader = match name {
        "fabric" => Loader::Fabric,
        "quilt" => Loader::Quilt,
        "forge" => Loader::Forge,
        "neoforge" => Loader::NeoForge,
        other => return Err(format!("unknown loader {other}").into()),
    };
    let version = if version.is_empty() {
        loader::releases(
            client,
            loader,
            game_version,
            &dirs.versions().join("loaders"),
        )
        .await?
        .into_iter()
        .find(|release| release.stable)
        .ok_or_else(|| format!("no stable {name} loader for Minecraft {game_version}"))?
        .version
    } else if selene_core::fs::is_plain_name(version) {
        version.to_owned()
    } else {
        return Err("invalid loader version".into());
    };
    println!("{loader:?} {version}");
    Ok(LoaderVersion { loader, version })
}

fn print_progress(stage: Stage, progress: Progress) {
    if progress.bytes_total == 0 && progress.files_total > 0 {
        print!(
            "\r{stage:?} {}/{} ({} bytes)",
            progress.files_done, progress.files_total, progress.bytes_done
        );
    } else {
        print!("\r{stage:?} {:3}%", progress.percent());
    }
}
