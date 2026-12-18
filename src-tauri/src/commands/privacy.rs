use selene_core::privacy::{self, PrivacyStatus};
use tauri::State;

use crate::error::CommandResult;
use crate::state::Launcher;

/// The date of the current privacy policy. The installer writes it once the user agrees, so
/// bump it here and in `nsis/hooks.nsh` whenever `PRIVACY.md` changes.
pub const PRIVACY_VERSION: &str = "2026-11-25";

#[tauri::command]
pub async fn privacy_status(launcher: State<'_, Launcher>) -> CommandResult<PrivacyStatus> {
    Ok(privacy::status(&launcher.data_dir, PRIVACY_VERSION).await?)
}

#[tauri::command]
pub async fn accept_privacy(launcher: State<'_, Launcher>) -> CommandResult<()> {
    privacy::accept(&launcher.data_dir, PRIVACY_VERSION).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_writes_the_same_version() {
        let hooks = include_str!("../../nsis/hooks.nsh");
        assert!(hooks.contains(&format!("!define PRIVACY_VERSION \"{PRIVACY_VERSION}\"")));
    }
}
