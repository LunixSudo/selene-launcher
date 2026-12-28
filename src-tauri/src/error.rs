use selene_core::auth::AuthError;
use serde::{Serialize, Serializer};

/// Errors sent to the UI. `kind` selects the translation and `message` carries the details.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("not signed in")]
    NotSignedIn,

    #[error("sign-in was cancelled")]
    SignInCancelled,

    #[error("the account needs a player name before it can play")]
    NeedsPlayerName,

    #[error("credential store: {0}")]
    Keyring(#[from] keyring::Error),

    #[error("unknown version {0}")]
    UnknownVersion(String),

    #[error("instance {0} is already running")]
    AlreadyRunning(String),

    #[error("the download was cancelled")]
    Cancelled,

    #[error("Forge for Minecraft 1.7.2 needs LegacyJavaFixer")]
    LegacyJavaFixer,

    #[error("check the existing copies of LegacyJavaFixer in this instance")]
    LegacyJavaFixerDisabled,

    #[error("{source}")]
    PackInstall {
        instance_id: String,
        source: Box<CommandError>,
    },

    #[error("a game is running or installing")]
    GameRunning,

    #[error("a separate server editor is open")]
    ServerEditorOpen,

    #[error("not a settings file of this launcher")]
    InvalidSettingsFile,

    #[error("the report is too long to open in the browser")]
    ReportTooLong,

    #[error("the launcher log could not be read")]
    LogUnavailable,

    #[error("could not start the game: {0}")]
    Spawn(#[source] std::io::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Core(#[from] selene_core::Error),
}

pub type CommandResult<T> = Result<T, CommandError>;

impl CommandError {
    fn kind(&self) -> &'static str {
        match self {
            Self::NotSignedIn => "notSignedIn",
            Self::SignInCancelled => "signInCancelled",
            Self::NeedsPlayerName => "needsPlayerName",
            Self::Keyring(_) => "keyring",
            Self::ReportTooLong => "reportTooLong",
            Self::LogUnavailable => "logUnavailable",
            Self::UnknownVersion(_) => "unknownVersion",
            Self::Core(selene_core::Error::UnknownInstance(_)) => "unknownInstance",
            Self::Core(selene_core::Error::PackIncomplete) => "packIncomplete",
            Self::Core(selene_core::Error::NoLoader) => "noLoader",
            Self::Core(selene_core::Error::NoWorld) => "noWorld",
            Self::Core(selene_core::Error::InvalidServerList) => "invalidServerList",
            Self::Core(selene_core::Error::ServerListChanged) => "serverListChanged",
            Self::Core(selene_core::Error::SaveChanged) => "saveChanged",
            Self::Core(selene_core::Error::ContentChanged) => "contentChanged",
            Self::Core(selene_core::Error::InvalidArchive) => "invalidArchive",
            Self::Core(selene_core::Error::NoCompatibleVersion) => "noCompatibleVersion",
            Self::Core(selene_core::Error::CurseForgeUnavailable) => "curseforgeUnavailable",
            Self::AlreadyRunning(_) => "alreadyRunning",
            Self::Core(selene_core::Error::JavaNotFound(_)) => "javaNotFound",
            Self::Core(selene_core::Error::InvalidJavaArgs) => "invalidJavaArgs",
            Self::GameRunning => "gameRunning",
            Self::ServerEditorOpen => "serverEditorOpen",
            Self::InvalidSettingsFile => "invalidSettingsFile",
            Self::Cancelled => "cancelled",
            Self::LegacyJavaFixer => "legacyJavaFixer",
            Self::LegacyJavaFixerDisabled => "legacyJavaFixerDisabled",
            Self::PackInstall { source, .. } => source.kind(),
            #[cfg(windows)]
            Self::Spawn(error)
                if error.raw_os_error()
                    == Some(
                        windows_sys::Win32::Foundation::ERROR_FILENAME_EXCED_RANGE.cast_signed(),
                    ) =>
            {
                "launchTooLong"
            }
            Self::Spawn(error) if error.kind() == std::io::ErrorKind::NotFound => "javaNotFound",
            Self::Spawn(_) => "spawn",
            Self::Io(err) | Self::Core(selene_core::Error::Io { source: err, .. }) => io_kind(err),
            Self::Core(selene_core::Error::RetryAfter(_)) => "serviceBusy",
            Self::Core(selene_core::Error::Http(error))
                if matches!(
                    error.status(),
                    Some(
                        reqwest::StatusCode::TOO_MANY_REQUESTS
                            | reqwest::StatusCode::SERVICE_UNAVAILABLE
                    )
                ) =>
            {
                "serviceBusy"
            }
            Self::Core(selene_core::Error::DownloadInterrupted { .. }) => "downloadInterrupted",
            Self::Core(
                selene_core::Error::ChecksumMismatch { .. } | selene_core::Error::NotTheFile { .. },
            ) => "fileMismatch",
            Self::Core(
                selene_core::Error::Http(_)
                | selene_core::Error::SourceStalled
                | selene_core::Error::NoDownloadSources,
            ) => "network",
            Self::Core(selene_core::Error::InvalidPack(_)) => "invalidPack",
            Self::Core(selene_core::Error::UnsupportedLoader(_)) => "unsupportedLoader",
            Self::Core(selene_core::Error::LoaderInstaller(_)) => "loaderInstaller",
            Self::Core(selene_core::Error::InvalidSkin) => "invalidSkin",
            Self::Core(selene_core::Error::Auth(error)) => match error {
                AuthError::Denied(_) | AuthError::InvalidCallback => "signInCancelled",
                AuthError::NoXboxAccount => "noXboxAccount",
                AuthError::RegionBlocked => "regionBlocked",
                AuthError::ChildAccount => "childAccount",
                AuthError::GameNotOwned => "gameNotOwned",
                AuthError::SessionExpired => "sessionExpired",
                AuthError::RateLimited => "rateLimited",
                AuthError::NameTaken => "nameTaken",
                AuthError::NameNotAllowed => "nameNotAllowed",
                AuthError::Service { .. } => "authService",
            },
            Self::Core(_) => "core",
        }
    }
}

fn io_kind(err: &std::io::Error) -> &'static str {
    if err.kind() == std::io::ErrorKind::StorageFull {
        "diskFull"
    } else {
        "io"
    }
}

#[derive(Serialize)]
struct Transfer {
    received: u64,
    total: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandFailure<'a> {
    kind: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    instance_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    server_code: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transfer: Option<Transfer>,
}

impl CommandError {
    fn interrupted_transfer(&self) -> Option<Transfer> {
        match self {
            Self::PackInstall { source, .. } => source.interrupted_transfer(),
            Self::Core(selene_core::Error::DownloadInterrupted {
                received,
                total: Some(total),
                ..
            }) if received < total => Some(Transfer {
                received: *received,
                total: *total,
            }),
            _ => None,
        }
    }
}

impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if !matches!(
            self,
            Self::Cancelled | Self::SignInCancelled | Self::LegacyJavaFixer
        ) {
            log::warn!("{}: {self}", self.kind());
        }

        let mut failure = CommandFailure {
            kind: self.kind(),
            message: self.to_string(),
            instance_id: None,
            server_code: None,
            transfer: self.interrupted_transfer(),
        };
        match self {
            Self::PackInstall { instance_id, .. } => failure.instance_id = Some(instance_id),
            Self::Core(selene_core::Error::Server(code)) => failure.server_code = Some(code),
            _ => {}
        }
        failure.serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use selene_core::Error;

    #[test]
    fn distinguishes_consent_from_a_conflicting_mod() {
        for (error, kind) in [
            (CommandError::LegacyJavaFixer, "legacyJavaFixer"),
            (
                CommandError::LegacyJavaFixerDisabled,
                "legacyJavaFixerDisabled",
            ),
        ] {
            let value = serde_json::to_value(error).unwrap();
            assert_eq!(value["kind"], kind);
            assert!(value["message"].is_string());
        }
    }

    #[test]
    fn reports_missing_java_when_the_executable_disappears_before_spawn() {
        let error = CommandError::Spawn(std::io::ErrorKind::NotFound.into());
        assert_eq!(error.kind(), "javaNotFound");
    }

    #[cfg(windows)]
    #[test]
    fn reports_the_windows_command_line_limit_for_java_only() {
        let error = || std::io::Error::from_raw_os_error(206);
        assert_eq!(CommandError::Spawn(error()).kind(), "launchTooLong");
        assert_eq!(CommandError::Io(error()).kind(), "io");
    }

    #[test]
    fn server_errors_include_a_stable_code_for_the_frontend() {
        let error = CommandError::Core(Error::Server("portUnavailable"));
        let value = serde_json::to_value(error).unwrap();
        assert_eq!(value["serverCode"], "portUnavailable");
        let ordinary = serde_json::to_value(CommandError::GameRunning).unwrap();
        assert!(ordinary.get("serverCode").is_none());
    }

    #[test]
    fn an_interrupted_transfer_reports_only_counts_in_the_progress_field() {
        let interrupted = |total| {
            CommandError::from(Error::DownloadInterrupted {
                origin: "https://example.com".into(),
                received: 4096,
                total,
                exhausted: true,
                source: reqwest::Client::new()
                    .get("invalid url")
                    .build()
                    .unwrap_err(),
            })
        };
        for size in [None, Some(1), Some(4096)] {
            let value = serde_json::to_value(interrupted(size)).unwrap();
            assert!(value.get("transfer").is_none());
        }
        let error = CommandError::PackInstall {
            instance_id: "demo".into(),
            source: Box::new(interrupted(Some(46_903_164))),
        };
        let value = serde_json::to_value(error).unwrap();
        assert_eq!(value["kind"], "downloadInterrupted");
        assert_eq!(value["instanceId"], "demo");
        assert_eq!(
            value["transfer"],
            serde_json::json!({"received": 4096, "total": 46_903_164})
        );
    }

    #[test]
    fn interrupted_pack_identifies_the_new_instance_without_losing_the_error() {
        let error = CommandError::PackInstall {
            instance_id: "demo".into(),
            source: Box::new(CommandError::from(Error::InvalidPack(
                "broken archive".into(),
            ))),
        };
        let value = serde_json::to_value(error).unwrap();
        assert_eq!(value["kind"], "invalidPack");
        assert_eq!(value["instanceId"], "demo");
    }

    #[test]
    fn content_errors_keep_their_ui_translation_keys() {
        for (error, kind) in [
            (Error::UnknownInstance("demo".into()), "unknownInstance"),
            (Error::PackIncomplete, "packIncomplete"),
            (Error::NoWorld, "noWorld"),
            (Error::InvalidArchive, "invalidArchive"),
            (Error::NoLoader, "noLoader"),
            (Error::NoCompatibleVersion, "noCompatibleVersion"),
            (Error::CurseForgeUnavailable, "curseforgeUnavailable"),
            (
                Error::RetryAfter(std::time::Duration::from_secs(30)),
                "serviceBusy",
            ),
            (
                Error::NotTheFile {
                    url: String::new(),
                    reason: "a web page",
                },
                "fileMismatch",
            ),
            (
                Error::ChecksumMismatch {
                    url: String::new(),
                    expected: "abc".into(),
                    actual: "def".into(),
                },
                "fileMismatch",
            ),
        ] {
            let value = serde_json::to_value(CommandError::from(error)).unwrap();
            assert_eq!(value["kind"], kind);
            assert!(value["message"].is_string());
        }
    }
}
