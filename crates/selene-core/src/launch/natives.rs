use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use super::LaunchOptions;
use crate::rules::Environment;
use crate::version::VersionInfo;
use crate::{Error, Result, archive};

pub fn extract_natives(version: &VersionInfo, options: &LaunchOptions) -> Result<()> {
    let env = Environment::current(options.features());
    for library in version.libraries(&env) {
        let Some(path) = library
            .native_artifact(&env)
            .and_then(|artifact| artifact.path.as_ref())
        else {
            continue;
        };
        let jar = options.libraries_dir.join(path);
        extract_jar(&jar, &options.natives_dir)?;
    }
    Ok(())
}

fn extract_jar(jar: &Path, target: &Path) -> Result<()> {
    let mut archive = archive::open(jar)?;
    let mut left = archive::ARCHIVE_LIMIT;
    if let (Some(parent), Some(name)) = (target.parent(), target.file_name()) {
        crate::fs::check_unlinked(parent, Path::new(name))?;
    }

    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|_| Error::InvalidArchive)?;
        let name = entry.name().map_err(|_| Error::InvalidArchive)?;
        if entry.is_dir() || name.starts_with("META-INF/") {
            continue;
        }
        let path = archive::relative(&name).ok_or(Error::InvalidArchive)?;
        let size = entry.size();
        if entry.is_symlink() || size > left {
            return Err(Error::InvalidArchive);
        }
        left -= size;
        crate::fs::check_unlinked(target, path)?;
        let dest = target.join(path);

        // A running game can keep a matching DLL locked on Windows.
        if matches_entry(&dest, size, entry.crc32()).map_err(|e| Error::io(&dest, e))? {
            continue;
        }

        let stage = crate::fs::stage_copy(&dest, entry, size).map_err(|e| Error::io(&dest, e))?;
        crate::fs::replace_staged_blocking(stage.into_temp_path(), &dest)?;
    }
    Ok(())
}

fn matches_entry(path: &Path, size: u64, crc: u32) -> io::Result<bool> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if file.metadata()?.len() != size {
        return Ok(false);
    }
    let mut input = file.take(size + 1);
    let mut hash = crc32fast::Hasher::new();
    let mut buffer = [0; 16 * 1024];
    loop {
        let len = input.read(&mut buffer)?;
        if len == 0 {
            return Ok(input.limit() == 1 && hash.finalize() == crc);
        }
        hash.update(&buffer[..len]);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;

    fn native_jar(root: &Path) -> PathBuf {
        let jar = root.join("natives.jar");
        let mut zip = ZipWriter::new(fs::File::create(&jar).unwrap());
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("META-INF/MANIFEST.MF", stored).unwrap();
        zip.write_all(b"manifest").unwrap();
        zip.start_file("sound.dll", stored).unwrap();
        zip.write_all(b"audio payload").unwrap();
        zip.finish().unwrap();
        jar
    }

    #[test]
    fn repairs_a_library_with_the_right_size_and_wrong_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let jar = native_jar(dir.path());
        let dll = dir.path().join("sound.dll");
        fs::write(&dll, b"wrong payload").unwrap();
        extract_jar(&jar, dir.path()).unwrap();
        assert_eq!(fs::read(&dll).unwrap(), b"audio payload");
        assert!(!dir.path().join("META-INF").exists());
    }

    #[test]
    fn incomplete_native_extraction_keeps_the_installed_file() {
        let dir = tempfile::tempdir().unwrap();
        let jar = native_jar(dir.path());
        let dll = dir.path().join("sound.dll");
        fs::write(&dll, b"installed").unwrap();
        let mut bytes = fs::read(&jar).unwrap();
        let at = bytes.windows(5).position(|s| s == b"audio").unwrap();
        bytes[at] ^= 1;
        fs::write(&jar, bytes).unwrap();
        assert!(extract_jar(&jar, dir.path()).is_err());
        assert_eq!(fs::read(dll).unwrap(), b"installed");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
