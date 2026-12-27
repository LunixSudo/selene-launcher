//! Portable server data and the text files shown in the launcher.

mod project;
mod properties;
pub use project::{ServerArchive, inspect_archive};
mod snapshots;
pub use snapshots::{Snapshot, create_snapshot, restore_snapshot, snapshot_path, snapshots};

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::{ZipWriter, write::SimpleFileOptions};

use super::{Engine, Server, invalid};
use crate::archive::{self, ARCHIVE_LIMIT, ENTRY_LIMIT};
use crate::editor::{self, EditError};
use crate::fs::portable_name;
use crate::{Error, Result};

const TEXT_EXTENSIONS: &[&str] = &[
    "astro",
    "atom",
    "bash",
    "bash_profile",
    "bashrc",
    "bat",
    "bbmodel",
    "c",
    "cc",
    "cfg",
    "cjs",
    "clj",
    "cljc",
    "cljs",
    "cls",
    "cmake",
    "cmd",
    "coffee",
    "comp",
    "conf",
    "containerfile",
    "cpp",
    "cs",
    "csproj",
    "css",
    "csx",
    "cts",
    "cxx",
    "dart",
    "ddl",
    "diff",
    "dml",
    "dockerfile",
    "dpr",
    "editorconfig",
    "edn",
    "env",
    "erl",
    "es6",
    "feature",
    "frag",
    "fs",
    "fsh",
    "fsi",
    "fsproj",
    "fsx",
    "gemspec",
    "geojson",
    "geom",
    "gitconfig",
    "glsl",
    "go",
    "gradle",
    "groovy",
    "gvy",
    "h",
    "har",
    "hh",
    "hpp",
    "hrl",
    "hs",
    "htm",
    "html",
    "http",
    "hxx",
    "ini",
    "inl",
    "ino",
    "ipynb",
    "j2",
    "jade",
    "java",
    "jinja",
    "jinja2",
    "jl",
    "js",
    "json",
    "json5",
    "jsonc",
    "jsx",
    "ksh",
    "kt",
    "kts",
    "lang",
    "less",
    "lhs",
    "log",
    "lua",
    "m",
    "markdown",
    "mcfunction",
    "mcmeta",
    "md",
    "mdown",
    "mdx",
    "mjs",
    "ml",
    "mli",
    "mm",
    "mts",
    "mysql",
    "nginx",
    "pas",
    "patch",
    "pgsql",
    "php",
    "phpt",
    "phtml",
    "pl",
    "plist",
    "pm",
    "pom",
    "pp",
    "profile",
    "properties",
    "proto",
    "ps1",
    "psd1",
    "psm1",
    "pug",
    "pxd",
    "pxi",
    "py",
    "py3",
    "pyi",
    "pyw",
    "pyx",
    "r",
    "rake",
    "rb",
    "rest",
    "rs",
    "rscript",
    "rss",
    "ru",
    "sass",
    "sbt",
    "sc",
    "scala",
    "scss",
    "sh",
    "sk",
    "skript",
    "sql",
    "sty",
    "svelte",
    "svg",
    "swift",
    "tesc",
    "tese",
    "tex",
    "text",
    "toml",
    "ts",
    "tsx",
    "txt",
    "vb",
    "vba",
    "vbproj",
    "vbs",
    "vert",
    "vsh",
    "vue",
    "xhtml",
    "xml",
    "xsd",
    "xsl",
    "xslt",
    "yaml",
    "yml",
    "zsh",
    "zshrc",
];
const MANIFEST: &str = "selene-project.json";

#[derive(Serialize)]
pub struct Entry {
    name: String,
    directory: bool,
    editable: bool,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: u32,
    engine: Engine,
    version: String,
    #[serde(default)]
    name: Option<String>,
}

// These files belong to this installation or store settings specific to this machine.
pub(super) fn managed(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with('.')
        || matches!(
            lower.as_str(),
            "selene-server.json"
                | "selene-project.json"
                | "eula.txt"
                | "server.jar"
                | "fabric-server-launch.jar"
                | "fabric-server-launcher.properties"
                | "quilt-server-launch.jar"
                | "quilt-server-launcher.properties"
                | "run.bat"
                | "run.sh"
                | "user_jvm_args.txt"
                | "libraries"
                | "versions"
                | "cache"
                | "logs"
                | "crash-reports"
                | "backups"
        )
}

fn project_path(name: &str) -> Result<&Path> {
    let path = archive::relative(name).ok_or_else(|| invalid("invalidPath"))?;
    if managed(name.split('/').next().unwrap_or_default()) {
        return Err(invalid("invalidPath"));
    }
    Ok(path)
}

fn supported_text(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "dockerfile" | "containerfile" | "rakefile" | "gemfile" | "jenkinsfile" | "makefile"
    ) || name
        .rsplit_once('.')
        .is_some_and(|(_, ext)| TEXT_EXTENSIONS.contains(&ext))
}

pub fn text_path(name: &str) -> Result<&Path> {
    let path = project_path(name)?;
    if !supported_text(path) {
        return Err(invalid("invalidPath"));
    }
    Ok(path)
}

pub fn files(dir: &Path, name: &str) -> Result<Vec<Entry>> {
    let mut remaining = usize::MAX;
    read_folder(dir, name, &mut remaining)
}

fn read_folder(dir: &Path, name: &str, remaining: &mut usize) -> Result<Vec<Entry>> {
    let folder = if name.is_empty() {
        dir.to_owned()
    } else {
        let rel = project_path(name)?;
        crate::fs::check_unlinked(dir, rel)?;
        dir.join(rel)
    };
    let mut entries = Vec::new();
    for item in fs::read_dir(&folder).map_err(|e| Error::io(&folder, e))? {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
        let item = item.map_err(|e| Error::io(&folder, e))?;
        let Ok(child) = item.file_name().into_string() else {
            continue;
        };
        if !portable_name(&child) || (name.is_empty() && managed(&child)) {
            continue;
        }
        let meta = item.metadata().map_err(|e| Error::io(item.path(), e))?;
        if !crate::fs::is_link(&meta) && (meta.is_dir() || meta.is_file()) {
            entries.push(Entry {
                editable: meta.is_file() && supported_text(Path::new(&child)),
                name: child,
                directory: meta.is_dir(),
            });
        }
    }
    entries.sort_by(|a, b| {
        b.directory
            .cmp(&a.directory)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

#[derive(Serialize)]
pub struct FileIndex {
    paths: Vec<String>,
    truncated: bool,
}

pub fn file_index(dir: &Path) -> Result<FileIndex> {
    // Check the top configuration folders before world data. Quick open only needs file names.
    let mut folders = std::collections::VecDeque::from([String::new()]);
    let mut remaining = 20_000;
    let mut paths = Vec::new();
    while let Some(folder) = folders.pop_front() {
        for item in read_folder(dir, &folder, &mut remaining)? {
            if !item.directory && !item.editable {
                continue;
            }
            let path = if folder.is_empty() {
                item.name
            } else {
                format!("{folder}/{}", item.name)
            };
            if project_path(&path).is_err() {
                continue;
            }
            if item.directory {
                folders.push_back(path);
            } else {
                paths.push(path);
            }
        }
        if remaining == 0 {
            break;
        }
    }
    Ok(FileIndex {
        paths,
        truncated: remaining == 0,
    })
}

fn checked_text_path(dir: &Path, name: &str) -> Result<PathBuf> {
    let rel = text_path(name)?;
    crate::fs::check_unlinked(dir, rel)?;
    Ok(dir.join(rel))
}

pub fn validate_new_file(dir: &Path, name: &str) -> Result<()> {
    let path = checked_text_path(dir, name)?;
    if path.try_exists().map_err(|e| Error::io(&path, e))? {
        return Err(invalid("editConflict"));
    }
    Ok(())
}

pub(super) fn edit_error(error: EditError) -> Error {
    invalid(match error {
        EditError::InvalidPath => "invalidPath",
        EditError::FileTooLarge => "fileTooLarge",
        EditError::EditConflict => "editConflict",
        EditError::ReadOnly => "readOnly",
        EditError::Io => "io",
    })
}

pub fn read_text(dir: &Path, name: &str) -> Result<String> {
    editor::read(&checked_text_path(dir, name)?).map_err(edit_error)
}

pub fn write_text(dir: &Path, name: &str, text: &str, original: Option<&str>) -> Result<()> {
    let path = checked_text_path(dir, name)?;
    if original.is_none() {
        let parent = path.parent().ok_or_else(|| invalid("invalidPath"))?;
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    editor::write(&path, text, original).map_err(edit_error)
}

fn walk(
    dir: &Path,
    relative_dir: &Path,
    visit: &mut impl FnMut(&Path, bool) -> Result<()>,
) -> Result<()> {
    let mut pending = vec![relative_dir.to_owned()];
    while let Some(rel) = pending.pop() {
        let folder = dir.join(&rel);
        for item in fs::read_dir(&folder).map_err(|e| Error::io(&folder, e))? {
            let item = item.map_err(|e| Error::io(&folder, e))?;
            let path = item.path();
            let meta = path.symlink_metadata().map_err(|e| Error::io(&path, e))?;
            if crate::fs::is_link(&meta) || !(meta.is_dir() || meta.is_file()) {
                return Err(invalid("invalidPath"));
            }
            let next = rel.join(item.file_name());
            visit(&next, meta.is_dir())?;
            if meta.is_dir() {
                pending.push(next);
            }
        }
    }
    Ok(())
}

fn zip_outside(dir: &Path, path: &Path) -> Result<PathBuf> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("zip"))
    {
        return Err(invalid("invalidPath"));
    }
    let parent = path.parent().ok_or_else(|| invalid("invalidPath"))?;
    let parent = parent.canonicalize().map_err(|e| Error::io(parent, e))?;
    if parent.starts_with(dir.canonicalize().map_err(|e| Error::io(dir, e))?) {
        return Err(invalid("invalidPath"));
    }
    Ok(parent.join(path.file_name().ok_or_else(|| invalid("invalidPath"))?))
}

pub fn export_zip(dir: &Path, server: &Server, path: &Path) -> Result<()> {
    let path = zip_outside(dir, path)?;
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or_else(|| invalid("invalidPath"))?)
            .map_err(|e| Error::io(&path, e))?;
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(temp.as_file_mut());
    let ze = |e: zip::result::ZipError| Error::io(&path, e.into());
    zip.start_file(MANIFEST, options).map_err(ze)?;
    let manifest = Manifest {
        format: 1,
        engine: server.engine,
        version: server.version.clone(),
        name: Some(server.name.clone()),
    };
    let bytes = serde_json::to_vec(&manifest)?;
    zip.write_all(&bytes).map_err(|e| Error::io(&path, e))?;
    let mut count = 1;
    let mut total = bytes.len() as u64;
    let mut add = |rel: &Path, directory: bool| -> Result<()> {
        let name = rel
            .to_str()
            .ok_or_else(|| invalid("invalidPath"))?
            .replace('\\', "/");
        project_path(&name)?;
        count += 1;
        if count > ENTRY_LIMIT {
            return Err(invalid("fileTooLarge"));
        }
        if directory {
            zip.add_directory(format!("{name}/"), options).map_err(ze)?;
        } else {
            let source = dir.join(rel);
            let file = File::open(&source).map_err(|e| Error::io(&source, e))?;
            let size = file.metadata().map_err(|e| Error::io(&source, e))?.len();
            total = total.saturating_add(size);
            if total > ARCHIVE_LIMIT {
                return Err(invalid("fileTooLarge"));
            }
            zip.start_file(name, archive::file_options(&source, size))
                .map_err(ze)?;
            let written =
                io::copy(&mut file.take(size + 1), &mut zip).map_err(|e| Error::io(&source, e))?;
            if written != size {
                return Err(invalid("editConflict"));
            }
        }
        Ok(())
    };
    for entry in files(dir, "")? {
        let rel = Path::new(&entry.name);
        add(rel, entry.directory)?;
        if entry.directory {
            walk(dir, rel, &mut add)?;
        }
    }
    zip.finish().map_err(ze)?;
    temp.persist(&path).map_err(|e| Error::io(&path, e.error))?;
    Ok(())
}

fn archive_error(error: Error) -> Error {
    match error {
        Error::InvalidArchive => invalid("incompatibleArchive"),
        other => other,
    }
}

fn history_path(dir: &Path) -> Result<PathBuf> {
    let root = dir.parent().ok_or_else(|| invalid("invalidPath"))?;
    let rel = Path::new(".history").join(dir.file_name().ok_or_else(|| invalid("invalidPath"))?);
    crate::fs::check_unlinked(root, &rel)?;
    Ok(root.join(rel))
}

pub fn history(dir: &Path) -> Result<PathBuf> {
    let path = history_path(dir)?;
    fs::create_dir_all(&path).map_err(|e| Error::io(&path, e))?;
    Ok(path)
}

fn snapshot_slot(dir: &Path, prefix: &str) -> Result<tempfile::TempDir> {
    let backups = history(dir)?;
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(&backups)
        .map_err(|e| Error::io(&backups, e))
}

fn retire_previous(slot: tempfile::TempDir, previous: &Path) -> Result<()> {
    let dest = slot.path().join("server");
    fs::rename(previous, &dest).map_err(|e| Error::io(previous, e))?;
    let _ = slot.keep();
    Ok(())
}

/// If the swap stops halfway through, we know where to find the complete old project.
pub fn recover(root: &Path) -> Result<()> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Error::io(root, e)),
    };
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(root, e))?;
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|n| n.strip_prefix(".previous-"))
            .filter(|s| super::valid_id(s))
        else {
            continue;
        };
        let previous = entry.path();
        crate::fs::check_unlinked(root, Path::new(&name))?;
        let dir = super::folder(root, id)?;
        if dir.try_exists().map_err(|e| Error::io(&dir, e))? {
            retire_previous(snapshot_slot(&dir, "snapshot-")?, &previous)?;
        } else {
            fs::rename(&previous, &dir).map_err(|e| Error::io(&dir, e))?;
        }
    }
    Ok(())
}

pub(super) fn replace_project(dir: &Path, stage: &tempfile::TempDir) -> Result<()> {
    let id = dir
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| super::valid_id(s))
        .ok_or_else(|| invalid("unknownServer"))?;
    let root = dir.parent().ok_or_else(|| invalid("invalidPath"))?;
    let name = format!(".previous-{id}");
    crate::fs::check_unlinked(root, Path::new(&name))?;
    let previous = root.join(name);
    if previous.try_exists().map_err(|e| Error::io(&previous, e))? {
        retire_previous(snapshot_slot(dir, "snapshot-")?, &previous)?;
    }
    let slot = snapshot_slot(dir, "snapshot-")?;
    let _publish = super::registry::PROJECTS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    fs::rename(dir, &previous).map_err(|e| Error::io(dir, e))?;
    if let Err(e) = fs::rename(stage.path(), dir) {
        fs::rename(&previous, dir).map_err(|rollback| Error::io(&previous, rollback))?;
        return Err(Error::io(dir, e));
    }
    if let Err(error) = retire_previous(slot, &previous) {
        fs::rename(dir, stage.path()).map_err(|e| Error::io(dir, e))?;
        fs::rename(&previous, dir).map_err(|e| Error::io(&previous, e))?;
        return Err(error);
    }
    Ok(())
}

pub(super) fn stage_except(dir: &Path, keep: impl Fn(&str) -> bool) -> Result<tempfile::TempDir> {
    let root = dir.parent().ok_or_else(|| invalid("invalidPath"))?;
    let stage = tempfile::Builder::new()
        .prefix(".stage-")
        .tempdir_in(root)
        .map_err(|e| Error::io(root, e))?;
    let mut copy = |rel: &Path, directory: bool| -> Result<()> {
        let dest = stage.path().join(rel);
        if directory {
            fs::create_dir(&dest).map_err(|e| Error::io(&dest, e))?;
        } else {
            fs::copy(dir.join(rel), &dest).map_err(|e| Error::io(&dest, e))?;
        }
        Ok(())
    };
    for item in fs::read_dir(dir).map_err(|e| Error::io(dir, e))? {
        let item = item.map_err(|e| Error::io(dir, e))?;
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| invalid("invalidPath"))?;
        if !keep(&name) {
            continue;
        }
        let rel = Path::new(&name);
        crate::fs::check_unlinked(dir, rel)?;
        let meta = item.metadata().map_err(|e| Error::io(item.path(), e))?;
        if !meta.is_file() && !meta.is_dir() {
            return Err(invalid("invalidPath"));
        }
        copy(rel, meta.is_dir())?;
        if meta.is_dir() {
            walk(dir, rel, &mut copy)?;
        }
    }
    Ok(stage)
}

pub fn import_zip(dir: &Path, server: &Server, path: &Path) -> Result<()> {
    let mut zip = archive::open(&zip_outside(dir, path)?).map_err(archive_error)?;
    let manifest = project::manifest(&mut zip)?;
    if manifest.engine != server.engine || manifest.version != server.version {
        return Err(invalid("incompatibleArchive"));
    }
    let stage = stage_except(dir, managed)?;
    project::unpack(&mut zip, stage.path(), None)?;
    replace_project(dir, &stage)
}

pub(super) fn level_folder(dir: &Path) -> Result<String> {
    let name = properties::level_name(&read_text(dir, "server.properties")?)?;
    if !portable_name(&name) || managed(&name) {
        return Err(invalid("invalidPath"));
    }
    if ["mods", "plugins", "config", "server.properties"]
        .iter()
        .any(|candidate| name.eq_ignore_ascii_case(candidate))
    {
        return Err(invalid("worldConflict"));
    }
    Ok(name)
}

fn world_directory(dir: &Path, name: &str, dimension: Option<&str>) -> Result<Option<String>> {
    let path = dir.join(name);
    if !path.try_exists().map_err(|e| Error::io(&path, e))? {
        return Ok(None);
    }
    let marker = Path::new(name).join("level.dat");
    crate::fs::check_unlinked(dir, &marker)?;
    if !dir.join(marker).is_file() {
        let dim = dimension.ok_or_else(|| invalid("worldConflict"))?;
        crate::fs::check_unlinked(&path, Path::new(dim))?;
        if !path.join(dim).is_dir() {
            return Err(invalid("worldConflict"));
        }
    }
    let actual = path.canonicalize().map_err(|e| Error::io(&path, e))?;
    let folder = actual
        .file_name()
        .and_then(|f| f.to_str())
        .ok_or_else(|| invalid("invalidPath"))?;
    Ok(Some(folder.to_owned()))
}

pub fn reset_world(dir: &Path, engine: Engine, template: Option<&Path>) -> Result<()> {
    let world = level_folder(dir)?;
    let main = world_directory(dir, &world, None)?;
    if main.is_none() && template.is_none() {
        return Err(invalid("noWorlds"));
    }
    let mut names: Vec<_> = main.into_iter().collect();
    if engine.plugins() {
        for (suffix, dim) in [("nether", "DIM-1"), ("the_end", "DIM1")] {
            names.extend(world_directory(
                dir,
                &format!("{world}_{suffix}"),
                Some(dim),
            )?);
        }
    }
    let stage = stage_except(dir, |name| !names.iter().any(|w| w == name))?;
    if stage
        .path()
        .join(&world)
        .try_exists()
        .map_err(|e| Error::io(dir, e))?
    {
        return Err(invalid("worldConflict"));
    }
    if let Some(path) = template {
        let scratch = tempfile::tempdir_in(stage.path()).map_err(|e| Error::io(stage.path(), e))?;
        let source = crate::saves::unpack_world(&zip_outside(dir, path)?, scratch.path())
            .map_err(archive_error)?;
        let dest = stage.path().join(&world);
        fs::rename(source, &dest).map_err(|e| Error::io(&dest, e))?;
        scratch.close().map_err(|e| Error::io(stage.path(), e))?;
    }
    replace_project(dir, &stage)
}

#[cfg(test)]
pub(super) mod tests;
