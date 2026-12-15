use std::io;
use std::path::PathBuf;

use super::{LaunchAccount, LaunchCommand, LaunchOptions, class_archive_args, tuned_jvm_args};
use crate::game::{GameDirs, Installed};
use crate::instance::{Instance, Instances};
use crate::version::VersionInfo;
use crate::{Error, Result, memory, saves};

/// Inputs supplied by the launcher for one start, independent of the saved instance.
pub struct LaunchRequest {
    pub account: LaunchAccount,
    pub server: Option<String>,
    pub world: Option<String>,
    pub resolution: Option<(u32, u32)>,
    pub total_memory_mb: u64,
    pub cores: usize,
}

impl LaunchOptions {
    /// Resolve per-instance overrides against the runtime and files installed for this version.
    pub async fn for_instance(
        dirs: &GameDirs,
        instances: &Instances,
        instance: &Instance,
        installed: &Installed,
        request: LaunchRequest,
    ) -> Result<Self> {
        instance.ensure_pack_ready()?;
        let java = java_executable(instance, installed)?;
        let game_dir = instances.game_dir(&instance.id);
        let world = request.world.filter(|_| request.server.is_none());
        if let Some(folder) = &world {
            let level = saves::world_dir(&game_dir, folder)?.join("level.dat");
            let metadata = level.metadata().map_err(|err| Error::io(&level, err))?;
            if !metadata.is_file() {
                return Err(Error::io(level, io::ErrorKind::NotFound.into()));
            }
        }
        let max_memory_mb = match instance.max_memory_mb {
            Some(amount) => amount,
            None => memory::for_game(&game_dir, request.total_memory_mb).await?,
        };
        let extra_jvm_args = jvm_args(instances, instance, installed, max_memory_mb, request.cores);

        Ok(Self {
            java,
            game_assets_dir: installed.game_assets(dirs, &game_dir)?,
            game_dir,
            assets_dir: dirs.assets(),
            libraries_dir: dirs.libraries(),
            versions_dir: dirs.versions(),
            natives_dir: dirs.natives(&installed.version.id),
            account: request.account,
            max_memory_mb,
            resolution: request.resolution,
            fullscreen: false,
            server: request.server,
            world,
            extra_jvm_args,
        })
    }

    /// Apply first-run settings before handing the command to the OS.
    pub fn prepare_command(
        &self,
        version: &VersionInfo,
        language: Option<&str>,
        fullscreen_on_start: Option<bool>,
    ) -> Result<LaunchCommand> {
        super::extract_natives(version, self)?;
        if let Some(language) = language {
            super::set_first_language(&self.game_dir, version, language)?;
        }
        if let Some(fullscreen) = fullscreen_on_start {
            super::set_option(
                &self.game_dir,
                "fullscreen",
                if fullscreen { "true" } else { "false" },
            )?;
        }
        Ok(super::build_command(version, self))
    }
}

fn java_executable(instance: &Instance, installed: &Installed) -> Result<PathBuf> {
    let Some(path) = &instance.java_path else {
        return Ok(installed.java.executable());
    };
    match path.metadata() {
        Ok(meta) if meta.is_file() => Ok(path.clone()),
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(Error::io(path, err)),
        _ => Err(Error::JavaNotFound(path.clone())),
    }
}

fn jvm_args(
    instances: &Instances,
    instance: &Instance,
    installed: &Installed,
    max_memory_mb: u32,
    cores: usize,
) -> Vec<String> {
    if !instance.auto_java_args {
        return instance
            .java_args
            .split_whitespace()
            .map(str::to_owned)
            .collect();
    }
    let mut args = tuned_jvm_args(max_memory_mb, cores);
    // The version manifest only tells us the major version of the bundled runtime.
    if instance.java_path.is_none()
        && let Some(java) = &installed.version.java_version
    {
        args.extend(class_archive_args(
            java.major_version,
            &instances.class_archive(&instance.id),
        ));
    }
    args
}
