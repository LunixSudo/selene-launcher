//! Portable server data and the text files shown in the launcher.

mod snapshots;
pub use snapshots::{Snapshot, restore_snapshot, snapshot_path, snapshots};

use std::fs::{self, File};
use std::io;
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
}

// These belong to the local installation or contain machine-specific state.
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
    // Visit shallow configuration folders before world data. Only names are needed for quick open.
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

fn edit_error(error: EditError) -> Error {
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
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    let mut zip = ZipWriter::new(temp.as_file_mut());
    let ze = |e: zip::result::ZipError| Error::io(&path, e.into());
    zip.start_file(MANIFEST, options).map_err(ze)?;
    let manifest = Manifest {
        format: 1,
        engine: server.engine,
        version: server.version.clone(),
    };
    serde_json::to_writer(&mut zip, &manifest)?;
    let mut count = 1;
    let mut total = 0u64;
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
            let mut file = File::open(&source).map_err(|e| Error::io(&source, e))?;
            total = total.saturating_add(file.metadata().map_err(|e| Error::io(&source, e))?.len());
            if total > ARCHIVE_LIMIT {
                return Err(invalid("fileTooLarge"));
            }
            zip.start_file(name, options).map_err(ze)?;
            io::copy(&mut file, &mut zip).map_err(|e| Error::io(&source, e))?;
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

fn retire_previous(dir: &Path, previous: &Path) -> Result<()> {
    let backups = history(dir)?;
    let slot = tempfile::Builder::new()
        .prefix("snapshot-")
        .tempdir_in(&backups)
        .map_err(|e| Error::io(&backups, e))?;
    let dest = slot.path().join("server");
    fs::rename(previous, &dest).map_err(|e| Error::io(previous, e))?;
    let _ = slot.keep();
    Ok(())
}

/// An interrupted directory swap leaves the complete old project at a known path.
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
            retire_previous(&dir, &previous)?;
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
    let previous = dir.with_file_name(format!(".previous-{id}"));
    if previous.try_exists().map_err(|e| Error::io(&previous, e))? {
        retire_previous(dir, &previous)?;
    }
    fs::rename(dir, &previous).map_err(|e| Error::io(dir, e))?;
    if let Err(e) = fs::rename(stage.path(), dir) {
        fs::rename(&previous, dir).map_err(|rollback| Error::io(&previous, rollback))?;
        return Err(Error::io(dir, e));
    }
    retire_previous(dir, &previous)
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
    let entry = zip
        .by_name(MANIFEST)
        .map_err(|_| invalid("incompatibleArchive"))?;
    let bytes =
        crate::fs::read_limited(entry, 16 * 1024).map_err(|_| invalid("incompatibleArchive"))?;
    let manifest: Manifest =
        serde_json::from_slice(&bytes).map_err(|_| invalid("incompatibleArchive"))?;
    if manifest.format != 1
        || manifest.engine != server.engine
        || manifest.version != server.version
    {
        return Err(invalid("incompatibleArchive"));
    }
    let stage = stage_except(dir, managed)?;
    archive::unpack(&mut zip, stage.path(), |name| {
        if name == MANIFEST {
            return Ok(false);
        }
        project_path(name)?;
        Ok(true)
    })
    .map_err(archive_error)?;
    replace_project(dir, &stage)
}

pub(super) fn level_folder(dir: &Path) -> Result<String> {
    let text = read_text(dir, "server.properties")?;
    let mut name = "world";
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("level-name") {
            let rest = rest.trim_start();
            if let Some(value) = rest.strip_prefix(['=', ':']) {
                name = value.trim_start();
            } else if !rest.is_empty() {
                return Err(invalid("invalidPath"));
            }
        }
    }
    if !portable_name(name) || managed(name) {
        return Err(invalid("invalidPath"));
    }
    Ok(name.to_owned())
}

pub fn reset_world(dir: &Path, template: Option<&Path>) -> Result<()> {
    let world = level_folder(dir)?;
    let marker = Path::new(&world).join("level.dat");
    crate::fs::check_unlinked(dir, &marker)?;
    if !dir.join(marker).is_file() && template.is_none() {
        return Err(invalid("noWorlds"));
    }
    let names = [
        world.clone(),
        format!("{world}_nether"),
        format!("{world}_the_end"),
    ];
    let stage = stage_except(dir, |name| !names.iter().any(|w| w == name))?;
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
pub(super) mod tests {
    use super::*;

    pub(in crate::server) fn fixture(root: &Path) -> (Server, PathBuf) {
        let id = "server-0123456789abcdef";
        let dir = root.join(id);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("server.properties"), "level-name=world\n").unwrap();
        fs::write(dir.join("server.jar"), "installed engine").unwrap();
        let server = Server {
            id: id.into(),
            name: "Local".into(),
            version: "1.21".into(),
            engine: Engine::Paper,
            build: "1".into(),
            port: 25565,
            memory_mb: 1024,
            runtime: "java-runtime-delta".into(),
        };
        (server, dir)
    }

    #[test]
    fn quick_open_only_indexes_visible_text_files() {
        let base = tempfile::tempdir().unwrap();
        let (_, dir) = fixture(base.path());
        for name in ["plugins/a", "plugins/b", "libraries", ".history"] {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("config.yml"), b"").unwrap();
        }
        fs::write(dir.join("eula.txt"), b"").unwrap();
        fs::write(dir.join("plugins/mod.jar"), b"").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, dir.join("plugins/back")).unwrap();
        let index = file_index(&dir).unwrap();
        assert!(!index.truncated);
        assert_eq!(
            index.paths,
            [
                "server.properties",
                "plugins/a/config.yml",
                "plugins/b/config.yml"
            ]
        );
    }

    #[test]
    fn editor_preserves_external_changes_and_limits_the_scope() {
        let base = tempfile::tempdir().unwrap();
        let (_, dir) = fixture(base.path());
        let path = "src/main/Main.java";
        validate_new_file(&dir, path).unwrap();
        write_text(&dir, path, "first", None).unwrap();
        assert!(validate_new_file(&dir, path).is_err());
        assert!(files(&dir, "src/main").unwrap()[0].editable);
        for name in [
            "src/Main.rs",
            "web/view.svelte",
            "config/server.yml",
            "Makefile",
        ] {
            validate_new_file(&dir, name).unwrap();
        }
        assert!(write_text(&dir, path, "duplicate", None).is_err());
        write_text(&dir, path, "second", Some("first")).unwrap();
        assert!(write_text(&dir, path, "third", Some("first")).is_err());
        assert_eq!(read_text(&dir, path).unwrap(), "second");
        for name in [
            "../note.txt",
            "eula.txt",
            "selene-server.json",
            "server.jar",
            "aux.txt",
            "notes:extra.txt",
        ] {
            assert!(validate_new_file(&dir, name).is_err());
            assert!(write_text(&dir, name, "content", None).is_err());
        }
        assert!(
            files(&dir, "")
                .unwrap()
                .iter()
                .any(|e| e.name == "src" && e.directory)
        );
    }

    #[test]
    fn project_round_trip_keeps_runtime_and_the_previous_files() {
        let base = tempfile::tempdir().unwrap();
        let (mut server, dir) = fixture(base.path());
        let file = "plugins/test/config.yml";
        write_text(&dir, file, "first", None).unwrap();
        let pack = base.path().join("project.zip");
        export_zip(&dir, &server, &pack).unwrap();
        assert!(archive::open(&pack).unwrap().by_name("server.jar").is_err());
        write_text(&dir, file, "second", Some("first")).unwrap();
        server.engine = Engine::Vanilla;
        assert!(import_zip(&dir, &server, &pack).is_err());
        assert_eq!(read_text(&dir, file).unwrap(), "second");
        server.engine = Engine::Paper;
        import_zip(&dir, &server, &pack).unwrap();
        assert_eq!(read_text(&dir, file).unwrap(), "first");
        assert_eq!(
            fs::read_to_string(dir.join("server.jar")).unwrap(),
            "installed engine"
        );
        let backup = fs::read_dir(history(&dir).unwrap())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path()
            .join("server");
        assert_eq!(read_text(&backup, file).unwrap(), "second");
    }

    #[test]
    fn interrupted_replacement_restores_the_previous_project() {
        let base = tempfile::tempdir().unwrap();
        let (server, dir) = fixture(base.path());
        fs::rename(&dir, base.path().join(format!(".previous-{}", server.id))).unwrap();
        recover(base.path()).unwrap();
        assert!(dir.join("server.properties").is_file());
    }

    #[test]
    fn clean_world_retains_its_backup_and_sibling_files() {
        let base = tempfile::tempdir().unwrap();
        let (_, dir) = fixture(base.path());
        fs::create_dir(dir.join("world")).unwrap();
        fs::write(dir.join("world/level.dat"), b"previous world").unwrap();
        write_text(&dir, "config/settings.yml", "name: home", None).unwrap();
        reset_world(&dir, None).unwrap();
        assert!(!dir.join("world").exists());
        assert_eq!(
            read_text(&dir, "config/settings.yml").unwrap(),
            "name: home"
        );
        let snapshot = fs::read_dir(history(&dir).unwrap())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(
            fs::read(snapshot.join("server/world/level.dat")).unwrap(),
            b"previous world"
        );
    }
}
