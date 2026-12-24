use std::io;
use std::path::Path;

use super::language_for;
use crate::editor::{self, EditError};
use crate::version::VersionInfo;
use crate::{Error, Result};

pub fn set_first_language(game_dir: &Path, version: &VersionInfo, language: &str) -> Result<()> {
    let path = game_dir.join("options.txt");
    if path.try_exists().map_err(|e| Error::io(&path, e))? {
        return Ok(());
    }

    let language = language_for(version, language);
    match editor::write(&path, &format!("lang:{language}\n"), None) {
        Ok(()) | Err(EditError::EditConflict) => Ok(()),
        Err(e) => Err(Error::io(path, io::Error::other(e))),
    }
}

pub fn set_option(game_dir: &Path, key: &str, value: &str) -> Result<()> {
    let path = game_dir.join("options.txt");
    let edit_error = |e| Error::io(&path, io::Error::other(e));
    let original = path
        .try_exists()
        .map_err(|e| Error::io(&path, e))?
        .then(|| editor::read_bytes(&path))
        .transpose()
        .map_err(edit_error)?;
    let bytes = original.as_deref().unwrap_or_default();
    let updated = replace_option(bytes, key.as_bytes(), value.as_bytes());
    if updated == bytes {
        return Ok(());
    }
    editor::write_bytes(&path, &updated, original.as_deref()).map_err(edit_error)
}

// Older versions can write settings in the system encoding.
fn replace_option(bytes: &[u8], key: &[u8], value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + key.len() + value.len() + 3);
    let mut found = false;
    let mut newline = None;
    let bom = b"\xef\xbb\xbf";
    let lines = bytes.strip_prefix(bom).unwrap_or(bytes);
    out.extend(&bytes[..bytes.len() - lines.len()]);

    let prefix = [key, b":"].concat();
    let setting = [prefix.as_slice(), value].concat();
    for line in lines.split_inclusive(|&byte| byte == b'\n') {
        let ending = line_ending(line);
        if !ending.is_empty() {
            newline = Some(ending);
        }
        if line.starts_with(&prefix) {
            out.extend(&setting);
            out.extend(ending);
            found = true;
        } else {
            out.extend(line);
        }
    }
    if !found {
        let newline = newline.unwrap_or(b"\n");
        if !lines.is_empty() && !lines.ends_with(b"\n") {
            out.extend(newline);
        }
        out.extend(&setting);
        out.extend(newline);
    }
    out
}

fn line_ending(line: &[u8]) -> &'static [u8] {
    if line.ends_with(b"\r\n") {
        b"\r\n"
    } else if line.ends_with(b"\n") {
        b"\n"
    } else {
        b""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_legacy_bytes_the_bom_and_unrelated_keys() {
        let input = b"\xef\xbb\xbffullscreen:false\r\nfullscreenMode:1\r\nkey:\xef\xf0\xe8\r\n";
        let result = replace_option(input, b"fullscreen", b"true");
        assert_eq!(
            result,
            b"\xef\xbb\xbffullscreen:true\r\nfullscreenMode:1\r\nkey:\xef\xf0\xe8\r\n"
        );
        assert_eq!(replace_option(&result, b"fullscreen", b"true"), result);
    }

    #[test]
    fn new_option_uses_existing_line_endings() {
        let result = replace_option(b"lang:ru_ru\r\nfps:60", b"fullscreen", b"false");
        assert_eq!(result, b"lang:ru_ru\r\nfps:60\r\nfullscreen:false\r\n");
    }
}
