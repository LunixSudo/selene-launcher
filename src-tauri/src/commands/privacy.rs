use selene_core::privacy::{self, PrivacyStatus};
use tauri::State;

use crate::error::CommandResult;
use crate::state::Launcher;

/// The installer records this revision too. Keep it in sync with `nsis/hooks.nsh`.
pub const PRIVACY_VERSION: &str = "2026-12-24";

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

    #[tokio::test]
    async fn manual_only_policy_needs_review_before_automatic_suggestions()
    -> Result<(), Box<dyn std::error::Error>> {
        let profile = tempfile::tempdir()?;
        privacy::accept(profile.path(), "2026-12-23.3").await?;
        let status = privacy::status(profile.path(), PRIVACY_VERSION).await?;
        assert!(status.updated && !status.accepted);

        privacy::accept(profile.path(), PRIVACY_VERSION).await?;
        let status = privacy::status(profile.path(), PRIVACY_VERSION).await?;
        assert!(status.accepted && !status.updated);
        Ok(())
    }
}
