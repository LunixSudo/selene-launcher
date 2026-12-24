use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, Url};
use tauri_plugin_opener::OpenerExt;

use crate::diagnostics;
use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;

const NEW_ISSUE: &str = "https://github.com/LunixSudo/selene-launcher/issues/new";
const MAX_URL_LEN: usize = 7500;
const MAX_LOG_CHARS: usize = 4000;
const MAX_DESCRIPTION_CHARS: usize = 2000;
const REPORT_FILE: &str = "selene-report.log";
const MAX_UI_ERROR_CHARS: usize = 2000;

#[tauri::command]
pub fn log_ui_error(message: String) {
    let end = message
        .char_indices()
        .nth(MAX_UI_ERROR_CHARS)
        .map_or(message.len(), |(i, _)| i);
    log::error!("interface: {}", &message[..end]);
}

#[tauri::command(async)]
pub fn open_logs_folder(app: AppHandle, launcher: State<'_, Launcher>) -> CommandResult<()> {
    let dir = launcher.data_dir.join("logs");
    std::fs::create_dir_all(&dir)?;
    super::saves::open_path(&app, &dir)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportDraft {
    version: String,
    system: String,
    game: String,
    description: String,
    log: Option<String>,
}

impl ReportDraft {
    fn url(&self) -> CommandResult<Url> {
        if self.description.trim().is_empty()
            || self.description.chars().count() > MAX_DESCRIPTION_CHARS
        {
            return Err(CommandError::ReportTooLong);
        }
        let mut url = Url::parse_with_params(
            NEW_ISSUE,
            [
                ("template", "bug_report.yml"),
                ("version", &self.version),
                ("system", &self.system),
                ("instance", &self.game),
                ("what", &self.description),
            ],
        )
        .map_err(std::io::Error::other)?;
        if let Some(log) = self.log.as_deref().filter(|log| !log.is_empty()) {
            url.query_pairs_mut().append_pair("log", log);
        }
        if url.as_str().len() > MAX_URL_LEN {
            return Err(CommandError::ReportTooLong);
        }
        Ok(url)
    }

    // Only the excerpt can shrink. The player's description must survive URL encoding intact.
    fn with_log(mut self, log: &str) -> CommandResult<Self> {
        self.url()?;
        let mut budget = MAX_LOG_CHARS;
        loop {
            self.log = Some(tail(log, budget).to_owned());
            match self.url() {
                Ok(_) => return Ok(self),
                Err(CommandError::ReportTooLong) if budget > 0 => budget /= 2,
                Err(err) => return Err(err),
            }
        }
    }
}

#[tauri::command]
pub async fn preview_report(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    description: String,
    game: String,
    with_log: bool,
) -> CommandResult<ReportDraft> {
    let draft = ReportDraft {
        version: app.package_info().version.to_string(),
        system: format!("{}, {}", system(), crate::hardware::summary()),
        game: game.trim().to_owned(),
        description: description.trim().to_owned(),
        log: None,
    };
    if with_log {
        draft.with_log(&read_log(&launcher.data_dir).await?)
    } else {
        draft.url()?;
        Ok(draft)
    }
}

#[tauri::command]
pub async fn report_problem(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    draft: ReportDraft,
) -> CommandResult<()> {
    let url = draft.url()?;
    let opener = app.opener();
    if draft.log.is_some() {
        let report = std::env::temp_dir()
            .join("SeleneLauncher")
            .join(REPORT_FILE);
        let log = read_log(&launcher.data_dir).await?;
        selene_core::fs::write_atomic(&report, log.as_bytes()).await?;
        opener.reveal_item_in_dir(&report).map_err(opener_error)?;
    }
    opener
        .open_url(url.as_str(), None::<&str>)
        .map_err(opener_error)
}

async fn read_log(data_dir: &Path) -> CommandResult<String> {
    let file = data_dir.join("logs/launcher.log");
    tokio::task::spawn_blocking(move || diagnostics::report_log(&file))
        .await
        .map_err(std::io::Error::other)?
        .map_err(|_| CommandError::LogUnavailable)
}

fn opener_error(err: tauri_plugin_opener::Error) -> CommandError {
    CommandError::Io(std::io::Error::other(err))
}

pub(crate) fn system() -> String {
    let os = sysinfo::System::long_os_version().unwrap_or_else(|_| std::env::consts::OS.into());
    format!("{os}, {}", std::env::consts::ARCH)
}

fn tail(log: &str, max: usize) -> &str {
    let Some((start, previous)) = log.char_indices().rev().nth(max) else {
        return log;
    };
    let rest = &log[start + previous.len_utf8()..];
    if previous == '\n' {
        return rest;
    }
    rest.split_once('\n')
        .filter(|(_, whole)| !whole.is_empty())
        .map_or(rest, |(_, whole)| whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(description: &str) -> ReportDraft {
        ReportDraft {
            version: "0.1.0".into(),
            system: "Windows 11 x86_64".into(),
            game: "1.21.4, Fabric".into(),
            description: description.into(),
            log: None,
        }
    }

    #[test]
    fn report_only_includes_the_reviewed_fields() {
        let input = "Не запускается + нет кнопки\n&labels=anything #1";
        let url = draft(input).url().unwrap();
        assert_eq!(url.as_str().split_once('?').unwrap().0, NEW_ISSUE);
        assert!(url.fragment().is_none());
        let params: Vec<_> = url.query_pairs().collect();
        assert_eq!(params.len(), 5);
        assert!(
            params
                .iter()
                .any(|(key, value)| key == "what" && value == input)
        );
        assert!(
            params
                .iter()
                .all(|(key, _)| key != "labels" && key != "log")
        );
    }

    #[test]
    fn a_long_log_makes_room_for_the_whole_description() {
        let input = "Ошибка при запуске\n".repeat(54);
        let log = "Длинная строка на русском\r\n".repeat(400);
        let preview = draft(&input).with_log(&log).unwrap();
        let excerpt = preview.log.as_deref().unwrap();
        assert!(!excerpt.is_empty() && log.ends_with(excerpt));
        let url = preview.url().unwrap();
        assert!(url.as_str().len() <= MAX_URL_LEN);
        assert!(
            url.query_pairs()
                .any(|(key, value)| key == "what" && value == input)
        );
        assert!(
            url.query_pairs()
                .any(|(key, value)| key == "log" && value == excerpt)
        );
    }

    #[test]
    fn rejects_oversized_descriptions_instead_of_truncating_them() {
        for description in ["x".repeat(MAX_DESCRIPTION_CHARS + 1), "界".repeat(1000)] {
            let problem = draft(&description);
            assert!(matches!(problem.url(), Err(CommandError::ReportTooLong)));
            assert!(matches!(
                problem.with_log("sample"),
                Err(CommandError::ReportTooLong)
            ));
        }
        let problem = draft(&"x".repeat(MAX_DESCRIPTION_CHARS));
        assert!(problem.url().is_ok());
    }

    #[tokio::test]
    async fn the_log_can_change_after_the_player_reviewed_the_draft() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        assert!(matches!(
            read_log(root).await,
            Err(CommandError::LogUnavailable)
        ));
        std::fs::create_dir(root.join("logs")).unwrap();
        let path = root.join("logs/launcher.log");
        std::fs::write(&path, "preview\n--accessToken sample\nend").unwrap();
        let preview = draft("problem")
            .with_log(&read_log(root).await.unwrap())
            .unwrap();
        let ipc = serde_json::to_string(&preview).unwrap();
        std::fs::write(&path, "later").unwrap();
        let from_ui: ReportDraft = serde_json::from_str(&ipc).unwrap();
        let url = from_ui.url().unwrap();
        assert!(
            url.query_pairs()
                .any(|(key, value)| key == "log" && value == "preview\n[redacted]\nend")
        );
        assert!(!url.as_str().contains("later"));
        assert!(!ipc.contains("sample"));
    }

    #[test]
    fn log_tail_never_exceeds_the_character_budget() {
        assert_eq!(tail("очень длинная строка", 6), "строка");
        assert_eq!(tail("a", 0), "");
        assert_eq!(tail("первая\nвторая", 6), "вторая");
    }

    #[test]
    fn keeps_the_end_of_the_log() {
        assert_eq!(tail("short", 100), "short");
        assert_eq!(tail("first line\nsecond\nthird", 10), "third");
        assert_eq!(tail("ab\nвторая\nтретья", 12), "третья");
    }
}
