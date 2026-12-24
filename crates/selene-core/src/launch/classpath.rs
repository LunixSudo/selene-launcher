use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use super::{Environment, LaunchOptions, VersionInfo};

pub(super) fn separator(env: &Environment) -> &'static str {
    if env.os == "windows" { ";" } else { ":" }
}

pub(super) fn needs_relative(options: &LaunchOptions, env: &Environment, args: &[String]) -> bool {
    let roots = [
        &options.libraries_dir,
        &options.versions_dir,
        &options.natives_dir,
    ];
    if roots
        .iter()
        .any(|root| root.as_os_str().to_string_lossy().contains(separator(env)))
    {
        return true;
    }

    // Leave room for quotes and the terminator in CreateProcessW's 32,767 UTF-16 units.
    env.os == "windows"
        && options.java.as_os_str().len() + args.iter().map(|arg| arg.len() + 3).sum::<usize>()
            > 32_000
}

pub(super) fn relative_to_game(path: &Path, game: &Path) -> PathBuf {
    if path.is_absolute() && game.is_absolute() {
        for parent in game.ancestors() {
            let Ok(tail) = path.strip_prefix(parent) else {
                continue;
            };
            let Ok(start) = game.strip_prefix(parent) else {
                break;
            };
            if !start
                .components()
                .chain(tail.components())
                .all(|part| matches!(part, Component::Normal(_)))
            {
                break;
            }
            let mut relative: PathBuf = start.components().map(|_| "..").collect();
            relative.push(tail);
            if !relative.as_os_str().is_empty() {
                return relative;
            }
        }
    }
    path.to_owned()
}

pub(super) fn classpath(
    version: &VersionInfo,
    libraries: &Path,
    versions: &Path,
    env: &Environment,
) -> String {
    let mut seen = HashSet::with_capacity(version.libraries.len());
    let mut value = String::new();
    for library in version.libraries(env) {
        let Some(path) = library
            .downloads
            .artifact
            .as_ref()
            .and_then(|jar| jar.path.as_deref())
        else {
            continue;
        };
        if seen.insert(Path::new(path)) {
            value.push_str(&libraries.join(path).to_string_lossy());
            value.push_str(separator(env));
        }
    }
    let client = versions
        .join(&version.id)
        .join(format!("{}.jar", version.id));
    value.push_str(&client.to_string_lossy());
    value
}
