use std::fs;
use std::path::Path;

use reqwest::Client;
use serde::{Deserialize, Serialize};

use super::{Engine, Server, bind_locally, folder, get, install, invalid, workspace};
use crate::manifest::{VersionEntry, VersionKind, VersionManifest};
use crate::{Error, Result};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: String,
    from_engine: Engine,
    from_version: String,
    engine: Engine,
    version: String,
    clean: bool,
}

#[derive(Serialize)]
pub struct Choices {
    versions: Vec<String>,
    older: Vec<String>,
}

fn release<'a>(manifest: &'a VersionManifest, id: &str) -> Result<&'a VersionEntry> {
    manifest
        .get(id)
        .filter(|v| v.kind == VersionKind::Release)
        .ok_or_else(|| invalid("unknownVersion"))
}

pub async fn choices(
    client: &Client,
    manifest: &VersionManifest,
    current: &Server,
    engine: Engine,
) -> Result<Choices> {
    let source = release(manifest, &current.version)?;
    let versions = install::versions(client, manifest, engine).await?;
    let older = versions
        .iter()
        .filter(|id| {
            manifest
                .get(id)
                .is_some_and(|v| v.release_time < source.release_time)
        })
        .cloned()
        .collect();
    Ok(Choices { versions, older })
}

impl Change {
    fn check(&self, current: &Server, downgrade: bool) -> Result<()> {
        if self.id != current.id
            || self.from_engine != current.engine
            || self.from_version != current.version
        {
            return Err(invalid("serverChanged"));
        }
        if downgrade && !self.clean {
            return Err(invalid("noDowngrade"));
        }
        if self.clean != downgrade
            || (self.engine == current.engine && self.version == current.version)
        {
            return Err(invalid("invalidSettings"));
        }
        Ok(())
    }
}

pub async fn change(
    client: &Client,
    root: &Path,
    cache: &Path,
    manifest: &VersionManifest,
    target: Change,
    progress: impl Fn(&str),
) -> Result<Server> {
    let current = get(root, &target.id).await?;
    let dir = folder(root, &target.id)?;
    let entry = release(manifest, &target.version)?;
    let old = release(manifest, &current.version)?;
    target.check(&current, entry.release_time < old.release_time)?;
    if !install::versions(client, manifest, target.engine)
        .await?
        .contains(&target.version)
    {
        return Err(invalid("unknownVersion"));
    }

    // Installers only see a new directory. No world or custom script is exposed to them.
    let work = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(root)
        .map_err(|e| Error::io(root, e))?;
    let (build, runtime) =
        install::prepare(client, work.path(), cache, entry, target.engine, &progress).await?;
    let next = Server {
        engine: target.engine,
        version: target.version,
        build,
        runtime,
        ..current.clone()
    };
    progress("backup");
    let working = dir.clone();
    let updated = next.clone();
    let stage = tokio::task::spawn_blocking(move || {
        stage_change(&working, &current, &updated, work.path(), target.clean)
    })
    .await
    .map_err(|_| invalid("invalidPath"))??;
    bind_locally(stage.path(), next.port).await?;
    crate::fs::write_atomic(
        &stage.path().join("selene-server.json"),
        &serde_json::to_vec_pretty(&next)?,
    )
    .await?;
    workspace::replace_project(&dir, &stage)?;
    Ok(next)
}

fn stage_change(
    dir: &Path,
    old: &Server,
    next: &Server,
    install: &Path,
    clean: bool,
) -> Result<tempfile::TempDir> {
    let keep_plugins = old.engine.plugins() && next.engine.plugins() && old.version == next.version;
    let world = if clean {
        None
    } else {
        Some(workspace::level_folder(dir)?)
    };
    if world.as_deref().is_some_and(|name| {
        ["mods", "plugins", "config"]
            .iter()
            .any(|d| d.eq_ignore_ascii_case(name))
    }) {
        return Err(invalid("worldConflict"));
    }
    let stage = workspace::stage_except(dir, |name| {
        if name.eq_ignore_ascii_case("eula.txt") {
            return true;
        }
        if clean || workspace::managed(name) {
            return false;
        }
        match name.to_ascii_lowercase().as_str() {
            "mods" => false,
            "plugins" => keep_plugins,
            _ => true,
        }
    })?;
    if let Some(world) = world
        && old.engine.plugins()
        && !next.engine.plugins()
    {
        to_vanilla(stage.path(), &world)?;
    }
    for entry in fs::read_dir(install).map_err(|e| Error::io(install, e))? {
        let item = entry.map_err(|e| Error::io(install, e))?;
        let name = item.file_name();
        if name.eq_ignore_ascii_case("eula.txt") {
            continue;
        }
        move_unique(&item.path(), &stage.path().join(name))?;
    }
    Ok(stage)
}

fn move_unique(source: &Path, dest: &Path) -> Result<()> {
    if !source.try_exists().map_err(|e| Error::io(source, e))? {
        return Ok(());
    }
    if dest.try_exists().map_err(|e| Error::io(dest, e))? {
        return Err(invalid("worldConflict"));
    }
    let parent = dest.parent().ok_or_else(|| invalid("invalidPath"))?;
    fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    fs::rename(source, dest).map_err(|e| Error::io(source, e))
}

fn to_vanilla(dir: &Path, world: &str) -> Result<()> {
    // Paper used separate dimension directories before 26.1. Newer worlds keep
    // the same layout but store a few global settings under the overworld.
    let main = dir.join(world);
    for (suffix, dim) in [("nether", "DIM-1"), ("the_end", "DIM1")] {
        let separate = dir.join(format!("{world}_{suffix}"));
        let legacy = separate.join(dim);
        if legacy.try_exists().map_err(|e| Error::io(&legacy, e))? {
            move_unique(&legacy, &main.join(dim))?;
            // Keep auxiliary Paper metadata out of the way if the server changes back.
            move_unique(
                &separate,
                &dir.join(".paper-worlds").join(format!("{world}_{suffix}")),
            )?;
        }
    }
    let data = main.join("dimensions/minecraft/overworld/data/minecraft");
    for name in [
        "game_rules.dat",
        "scheduled_events.dat",
        "wandering_trader.dat",
        "weather.dat",
        "world_gen_settings.dat",
    ] {
        move_unique(&data.join(name), &main.join("data/minecraft").join(name))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::workspace::tests::fixture;
    use super::*;

    #[test]
    fn switching_software_keeps_the_world_and_rejects_stale_requests() {
        let root = tempfile::tempdir().unwrap();
        let (old, dir) = fixture(root.path());
        let target = Change {
            id: old.id.clone(),
            from_version: old.version.clone(),
            from_engine: old.engine,
            engine: Engine::Fabric,
            version: old.version.clone(),
            clean: false,
        };
        assert!(target.check(&old, false).is_ok());
        assert!(target.check(&old, true).is_err());
        let next = Server {
            engine: Engine::Fabric,
            ..old.clone()
        };
        assert!(target.check(&next, false).is_err());
        for path in [
            "world_nether/DIM-1",
            "world_the_end/DIM1",
            "world/dimensions/minecraft/overworld/data/minecraft",
            "plugins",
            "libraries",
        ] {
            fs::create_dir_all(dir.join(path)).unwrap();
            fs::write(dir.join(path).join("weather.dat"), b"retained").unwrap();
        }
        fs::write(dir.join("eula.txt"), b"eula=false").unwrap();
        let install = tempfile::tempdir_in(root.path()).unwrap();
        fs::write(install.path().join("server.jar"), b"replacement").unwrap();
        let staged = stage_change(&dir, &old, &next, install.path(), false).unwrap();
        for path in ["world/DIM-1", "world/DIM1", "world/data/minecraft"] {
            assert_eq!(
                fs::read(staged.path().join(path).join("weather.dat")).unwrap(),
                b"retained"
            );
        }
        assert!(!staged.path().join("plugins").exists());
        assert!(!staged.path().join("libraries").exists());
        assert_eq!(
            fs::read(staged.path().join("eula.txt")).unwrap(),
            b"eula=false"
        );
        assert_eq!(
            fs::read(dir.join("server.jar")).unwrap(),
            b"installed engine"
        );
        fs::create_dir_all(dir.join("world/DIM1")).unwrap();
        assert!(stage_change(&dir, &old, &next, install.path(), false).is_err());
        let clean = stage_change(&dir, &old, &next, install.path(), true).unwrap();
        assert!(!clean.path().join("world").exists());
        assert!(clean.path().join("eula.txt").exists());
        assert!(dir.join("plugins/weather.dat").is_file());
    }
}
