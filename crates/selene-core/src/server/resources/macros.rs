//! Collect argument names from macro lines. No commands or argument values leave the reader.
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::fs::read_limited;

const MAX_FUNCTION: u64 = 64 * 1024;
const MAX_INPUT: u64 = 2 * 1024 * 1024;
const MAX_FILES: usize = 512;
const MAX_ARGUMENTS: usize = 64;

#[derive(Default)]
pub(super) struct Budget {
    files: usize,
    bytes: u64,
}

impl Budget {
    pub(super) fn reserve(&mut self, size: u64) -> bool {
        if size == 0
            || size > MAX_FUNCTION
            || self.files >= MAX_FILES
            || size > MAX_INPUT - self.bytes
        {
            return false;
        }
        self.files += 1;
        self.bytes += size;
        true
    }
}

pub(super) fn from_file(path: &Path, size: u64) -> Option<BTreeSet<String>> {
    if !super::regular(path) {
        return None;
    }
    parameters(File::open(path).ok()?, size)
}

pub(super) fn from_archive(file: zip::read::ZipFile<'_, File>) -> Option<BTreeSet<String>> {
    let size = file.size();
    parameters(file, size)
}

fn parameters(reader: impl Read, size: u64) -> Option<BTreeSet<String>> {
    let bytes = read_limited(reader, size).ok()?;
    if bytes.len() as u64 != size {
        return None;
    }
    let source = std::str::from_utf8(&bytes).ok()?;
    let mut keys = BTreeSet::new();
    let mut continued = false;
    for raw in source.lines() {
        let line = raw.trim();
        if !continued && !line.starts_with('$') {
            continue;
        }
        continued = line.ends_with('\\');
        for part in line.split("$(").skip(1) {
            if let Some((name, _)) = part.split_once(')')
                && (1..=64).contains(&name.len())
                && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                keys.insert(name);
                if keys.len() > MAX_ARGUMENTS {
                    return None;
                }
            }
        }
    }
    (!keys.is_empty()).then(|| keys.into_iter().map(str::to_owned).collect())
}
