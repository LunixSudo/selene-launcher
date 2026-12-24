use std::path::{Path, PathBuf};
use std::{fs, io};

use jiff::Timestamp;
use selene_core::download;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;

/// Command-line flag that starts an instance as soon as the launcher opens.
pub const LAUNCH_FLAG: &str = "--launch";
const RECORD_FILE: &str = "shortcut.json";
const ICON_PREFIX: &str = "shortcut-";

static SHORTCUTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug, Serialize, Deserialize)]
struct ShortcutRecord {
    path: PathBuf,
    #[serde(default)]
    target: PathBuf,
    #[serde(default)]
    sha1: String,
}

impl ShortcutRecord {
    fn read(folder: &Path, desktop: &Path) -> Option<Self> {
        let json = read_small_file(&folder.join(RECORD_FILE))?;
        let mut record: Self = serde_json::from_slice(&json).ok()?;
        if record.path.parent()? != desktop || !record.path.extension()?.eq_ignore_ascii_case("lnk")
        {
            return None;
        }
        let bytes = read_small_file(&record.path)?;
        let sha1 = download::sha1_bytes(&bytes);
        if record.sha1.is_empty() {
            record.target.clear();
        } else if record.sha1 != sha1 {
            return None;
        }

        // Older records only saved a path. Check which instance the link launches.
        let id = folder.file_name()?.to_str()?;
        let arguments = format!("{LAUNCH_FLAG} {id}");
        let icon = folder.join(ICON_PREFIX);
        if !contains_utf16(&bytes, &arguments) || !contains_utf16(&bytes, icon.to_str()?) {
            return None;
        }
        record.sha1 = sha1;
        Some(record)
    }

    fn unchanged(&self) -> bool {
        read_small_file(&self.path).is_some_and(|bytes| download::sha1_bytes(&bytes) == self.sha1)
    }

    fn remove_if_unchanged(&self) {
        if self.unchanged() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn read_small_file(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    (meta.is_file() && meta.len() <= 1024 * 1024).then(|| fs::read(path).ok())?
}

fn contains_utf16(bytes: &[u8], text: &str) -> bool {
    let marker: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.windows(marker.len()).any(|part| part == marker)
}

#[tauri::command]
pub async fn create_shortcut(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    created_at: Timestamp,
    icon: Vec<Vec<u8>>,
) -> CommandResult<()> {
    write_instance_shortcut(&app, &launcher, &id, created_at, icon, false).await
}

#[tauri::command]
pub async fn update_shortcut(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    created_at: Timestamp,
    icon: Vec<Vec<u8>>,
) -> CommandResult<()> {
    write_instance_shortcut(&app, &launcher, &id, created_at, icon, true).await
}

pub(super) fn recycle_instance(
    folder: &Path,
    desktop: Option<&Path>,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let _guard = SHORTCUTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let link = desktop.and_then(|path| ShortcutRecord::read(folder, path));
    recycle(folder)?;
    if let Some(link) = link {
        link.remove_if_unchanged();
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn remove_instance_shortcuts(instances: &Path, desktop: &Path, launcher: &Path) {
    if !fs::symlink_metadata(instances).is_ok_and(|meta| meta.is_dir()) {
        return;
    }
    let Ok(folders) = fs::read_dir(instances) else {
        return;
    };
    for folder in folders.flatten() {
        if folder.file_type().is_ok_and(|kind| kind.is_dir())
            && let Some(link) = ShortcutRecord::read(&folder.path(), desktop)
            && link.target == launcher
        {
            link.remove_if_unchanged();
        }
    }
}

async fn write_instance_shortcut(
    app: &AppHandle,
    launcher: &Launcher,
    id: &str,
    created_at: Timestamp,
    icon: Vec<Vec<u8>>,
    refresh: bool,
) -> CommandResult<()> {
    let instance = launcher.instances.require_created(id, created_at).await?;
    let desktop = app.path().desktop_dir().map_err(io::Error::other)?;
    let mut folder = launcher.game_dir(id)?;
    folder.pop();
    tokio::task::spawn_blocking(move || {
        let _guard = SHORTCUTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        save_shortcut(&folder, &desktop, &instance.name, &icon, refresh)
    })
    .await
    .map_err(io::Error::other)?
}

fn save_shortcut(
    folder: &Path,
    desktop: &Path,
    name: &str,
    icon: &[Vec<u8>],
    refresh: bool,
) -> CommandResult<()> {
    if !fs::symlink_metadata(folder)?.is_dir() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    }
    let previous = ShortcutRecord::read(folder, desktop);
    if refresh && previous.is_none() {
        return Ok(());
    }

    let id = folder
        .file_name()
        .and_then(|part| part.to_str())
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let ico = pngs_to_ico(icon);
    // Explorer caches icons by path.
    let icon_path = folder.join(format!(
        "{ICON_PREFIX}{}.ico",
        &download::sha1_bytes(&ico)[..8]
    ));
    selene_core::fs::write_atomic_blocking(&icon_path, &ico)?;

    let staged = tempfile::Builder::new()
        .prefix(".selene-")
        .tempfile_in(desktop)?
        .into_temp_path();
    let target = std::env::current_exe()?;
    write_shortcut(&target, &format!("{LAUNCH_FLAG} {id}"), &icon_path, &staged)?;
    let next = place_link(
        staged,
        desktop,
        &shortcut_name(name),
        previous.as_ref(),
        target,
    )?;
    let json = serde_json::to_vec(&next).map_err(io::Error::from)?;
    let renamed = previous.as_ref().is_none_or(|old| old.path != next.path);
    if let Err(error) = selene_core::fs::write_atomic_blocking(&folder.join(RECORD_FILE), &json) {
        if renamed {
            next.remove_if_unchanged();
        }
        return Err(error.into());
    }
    if renamed && let Some(old) = previous {
        old.remove_if_unchanged();
    }
    remove_old_icons(folder, &icon_path);
    Ok(())
}

fn shortcut_name(name: &str) -> String {
    let clean: String = name
        .trim()
        .chars()
        .take(80)
        .map(|ch| {
            if ch.is_control() || r#"<>:"/\|?*"#.contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let stem = clean.trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        "Selene".to_owned()
    } else if selene_core::fs::portable_name(stem) {
        stem.to_owned()
    } else {
        format!("Selene - {stem}")
    }
}

fn place_link(
    mut staged: tempfile::TempPath,
    desktop: &Path,
    name: &str,
    previous: Option<&ShortcutRecord>,
    target: PathBuf,
) -> io::Result<ShortcutRecord> {
    let sha1 = download::sha1_bytes(&fs::read(&staged)?);
    for index in 1..=1000 {
        let file = if index == 1 {
            format!("{name}.lnk")
        } else {
            format!("{name} ({index}).lnk")
        };
        let path = desktop.join(file);
        if let Some(old) = previous.filter(|old| old.path == path && old.unchanged()) {
            if old.sha1 != sha1 {
                staged.persist(&path).map_err(|err| err.error)?;
            }
            return Ok(ShortcutRecord { path, target, sha1 });
        }
        match staged.persist_noclobber(&path) {
            Ok(()) => return Ok(ShortcutRecord { path, target, sha1 }),
            Err(err) if err.error.kind() == io::ErrorKind::AlreadyExists => staged = err.path,
            Err(err) => return Err(err.error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn remove_old_icons(folder: &Path, keep: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path != keep
            && path.extension().is_some_and(|ext| ext == "ico")
            && let Some(hash) = path
                .file_stem()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix(ICON_PREFIX))
            && hash.len() == 8
            && let Some(bytes) = read_small_file(&path)
            && download::sha1_bytes(&bytes).starts_with(hash)
        {
            let _ = fs::remove_file(path);
        }
    }
}

/// An `.ico` holding PNG images. Windows picks the closest size instead of scaling the
/// largest one down, which leaves jagged rounded corners.
fn pngs_to_ico(pngs: &[Vec<u8>]) -> Vec<u8> {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;
    let count = u16::try_from(pngs.len()).unwrap_or(u16::MAX);
    let mut ico = vec![0, 0, 1, 0];
    ico.extend_from_slice(&count.to_le_bytes());

    let mut offset = HEADER + ENTRY * pngs.len();
    for png in pngs {
        // Width and height sit in the PNG header; 0 in an icon entry means 256.
        let side = png
            .get(16..20)
            .and_then(|bytes| bytes.try_into().ok())
            .map_or(0, u32::from_be_bytes);
        let side = u8::try_from(side).unwrap_or(0);
        ico.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&u32::try_from(png.len()).unwrap_or(u32::MAX).to_le_bytes());
        ico.extend_from_slice(&u32::try_from(offset).unwrap_or(u32::MAX).to_le_bytes());
        offset += png.len();
    }
    for png in pngs {
        ico.extend_from_slice(png);
    }
    ico
}

/// The instance id after `--launch`, if the launcher was started from a shortcut.
pub fn launch_arg(args: &[String]) -> Option<String> {
    let position = args.iter().position(|arg| arg == LAUNCH_FLAG)?;
    args.get(position + 1).cloned()
}

#[cfg(windows)]
fn write_shortcut(target: &Path, arguments: &str, icon: &Path, path: &Path) -> CommandResult<()> {
    let mut link = mslnk::ShellLink::new(target)
        .map_err(|err| CommandError::Io(std::io::Error::other(err)))?;
    link.set_arguments(Some(arguments.to_owned()));
    link.set_icon_location(Some(icon.to_string_lossy().into_owned()));
    if let Some(dir) = target.parent() {
        link.set_working_dir(Some(dir.to_string_lossy().into_owned()));
    }
    link.create_lnk(path)
        .map_err(|err| CommandError::Io(std::io::Error::other(err)))
}

#[cfg(not(windows))]
fn write_shortcut(
    _target: &Path,
    _arguments: &str,
    _icon: &Path,
    _path: &Path,
) -> CommandResult<()> {
    Err(CommandError::Io(std::io::Error::from(
        std::io::ErrorKind::Unsupported,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_names_are_valid_on_windows() {
        for (name, expected) in [
            (" А:Б? ", "А_Б_"),
            ("... ", "Selene"),
            ("COM1", "Selene - COM1"),
            ("aux.data", "Selene - aux.data"),
            ("Home...", "Home"),
        ] {
            assert_eq!(shortcut_name(name), expected);
        }
        assert_eq!(shortcut_name(&"я".repeat(150)).chars().count(), 80);
    }

    #[cfg(windows)]
    #[test]
    fn unrelated_links_and_custom_icons_survive_renames_and_recycling() {
        let root = tempfile::tempdir().unwrap();
        let desktop = root.path().join("desktop");
        let folder = root.path().join("winter");
        fs::create_dir(&desktop).unwrap();
        fs::create_dir(&folder).unwrap();
        let existing = desktop.join("Winter.lnk");
        let custom = folder.join("shortcut-12345678.ico");
        fs::write(&existing, b"other app").unwrap();
        fs::write(&custom, b"my icon").unwrap();
        save_shortcut(&folder, &desktop, "Winter", &[vec![1]], false).unwrap();
        let link = desktop.join("Winter (2).lnk");
        let initial = ShortcutRecord::read(&folder, &desktop).unwrap();
        assert_eq!(initial.path, link);
        assert!(custom.exists());
        save_shortcut(&folder, &desktop, "Winter", &[vec![2]], true).unwrap();
        let updated = ShortcutRecord::read(&folder, &desktop).unwrap();
        assert_eq!(updated.path, link);
        assert_ne!(initial.sha1, updated.sha1);

        let record = folder.join(RECORD_FILE);
        fs::write(&record, serde_json::json!({"path": link}).to_string()).unwrap();
        save_shortcut(&folder, &desktop, "Зима", &[vec![3]], true).unwrap();
        let renamed = desktop.join("Зима.lnk");
        assert!(!link.exists());
        assert!(renamed.is_file());
        assert!(
            recycle_instance(&folder, Some(&desktop), |_| Err(
                io::ErrorKind::PermissionDenied.into()
            ))
            .is_err()
        );
        assert!(renamed.is_file());
        let bin = root.path().join("bin");
        recycle_instance(&folder, Some(&desktop), |path| fs::rename(path, &bin)).unwrap();
        assert!(!renamed.exists());
        assert_eq!(
            fs::read(bin.join(custom.file_name().unwrap())).unwrap(),
            b"my icon"
        );
        assert_eq!(fs::read(&existing).unwrap(), b"other app");
    }

    #[cfg(windows)]
    #[test]
    fn a_replaced_or_relocated_shortcut_is_left_alone() {
        let root = tempfile::tempdir().unwrap();
        let desktop = root.path().join("desktop");
        let folder = root.path().join("home");
        fs::create_dir(&desktop).unwrap();
        fs::create_dir(&folder).unwrap();
        save_shortcut(&folder, &desktop, "Home", &[vec![1]], false).unwrap();
        let link = desktop.join("Home.lnk");
        let record = ShortcutRecord::read(&folder, &desktop).unwrap();
        assert!(ShortcutRecord::read(&folder, root.path()).is_none());
        let mut edited = fs::read(&link).unwrap();
        edited.extend_from_slice(b"edited");
        fs::write(&link, &edited).unwrap();
        record.remove_if_unchanged();
        save_shortcut(&folder, &desktop, "Renamed", &[vec![2]], true).unwrap();
        assert!(!desktop.join("Renamed.lnk").exists());
        assert_eq!(fs::read(&link).unwrap(), edited);

        fs::write(&link, b"different app").unwrap();
        fs::write(
            folder.join(RECORD_FILE),
            serde_json::json!({"path": link}).to_string(),
        )
        .unwrap();
        assert!(ShortcutRecord::read(&folder, &desktop).is_none());
        save_shortcut(&folder, &desktop, "Home", &[vec![2]], false).unwrap();
        assert!(desktop.join("Home (2).lnk").exists());
        assert_eq!(fs::read(link).unwrap(), b"different app");
    }

    #[cfg(windows)]
    #[test]
    fn uninstall_keeps_custom_links_and_links_to_other_installations() {
        let root = tempfile::tempdir().unwrap();
        let instances = root.path().join("instances");
        let desktop = root.path().join("Desktop");
        let launcher = std::env::current_exe().unwrap();
        fs::create_dir(&desktop).unwrap();
        for id in ["first", "edited", "second"] {
            let folder = instances.join(id);
            fs::create_dir_all(&folder).unwrap();
            save_shortcut(&folder, &desktop, id, &[vec![1]], false).unwrap();
        }
        let edited = desktop.join("edited.lnk");
        let mut changed = fs::read(&edited).unwrap();
        changed.extend_from_slice(b"custom properties");
        fs::write(&edited, &changed).unwrap();
        let personal = desktop.join("my shortcut.lnk");
        fs::copy(desktop.join("first.lnk"), &personal).unwrap();

        remove_instance_shortcuts(&instances, &desktop, &root.path().join("other.exe"));
        assert!(desktop.join("first.lnk").exists());
        remove_instance_shortcuts(&instances, &desktop, &launcher);
        assert!(!desktop.join("first.lnk").exists());
        assert!(!desktop.join("second.lnk").exists());
        assert!(personal.is_file());
        assert_eq!(fs::read(edited).unwrap(), changed);
        assert!(instances.join("first").is_dir());
    }

    #[test]
    fn reads_the_instance_to_launch() {
        let args = ["selene-launcher.exe", "--launch", "survival"].map(String::from);
        assert_eq!(launch_arg(&args).as_deref(), Some("survival"));
        assert_eq!(launch_arg(&args[..1]), None);
    }

    #[test]
    fn packs_pngs_into_an_icon_file() {
        let png = |side: u32| {
            let mut bytes = vec![0; 16];
            bytes.extend_from_slice(&side.to_be_bytes());
            bytes
        };
        let ico = pngs_to_ico(&[png(16), png(256)]);

        assert_eq!(&ico[..6], &[0, 0, 1, 0, 2, 0]);
        assert_eq!(ico[6], 16);
        assert_eq!(ico[22], 0);
        assert_eq!(u32::from_le_bytes(ico[18..22].try_into().unwrap()), 38);
        assert_eq!(u32::from_le_bytes(ico[34..38].try_into().unwrap()), 58);
        assert_eq!(ico.len(), 38 + 40);
    }
}
