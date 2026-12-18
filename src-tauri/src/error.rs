use selene_core::auth::AuthError;
use serde::{Serialize, Serializer};

/// Errors sent to the UI. `kind` picks the translated message, `message` has the details.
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

    #[error("{source}")]
    PackInstall {
        instance_id: String,
        source: Box<CommandError>,
    },

    #[error("a game is running or installing")]
    GameRunning,

    #[error("not a settings file of this launcher")]
    InvalidSettingsFile,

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
            Self::UnknownVersion(_) => "unknownVersion",
            Self::Core(selene_core::Error::UnknownInstance(_)) => "unknownInstance",
            Self::Core(selene_core::Error::PackIncomplete) => "packIncomplete",
            Self::Core(selene_core::Error::NoLoader) => "noLoader",
            Self::Core(selene_core::Error::NoWorld) => "noWorld",
            Self::Core(selene_core::Error::InvalidServerList) => "invalidServerList",
            Self::Core(selene_core::Error::ServerListChanged) => "serverListChanged",
            Self::Core(selene_core::Error::InvalidArchive) => "invalidArchive",
            Self::Core(selene_core::Error::NoCompatibleVersion) => "noCompatibleVersion",
            Self::AlreadyRunning(_) => "alreadyRunning",
            Self::Core(selene_core::Error::JavaNotFound(_)) => "javaNotFound",
            Self::Core(selene_core::Error::InvalidJavaArgs) => "invalidJavaArgs",
            Self::GameRunning => "gameRunning",
            Self::InvalidSettingsFile => "invalidSettingsFile",
            Self::Cancelled => "cancelled",
            Self::PackInstall { source, .. } => source.kind(),
            Self::Spawn(_) => "spawn",
            Self::Io(err) | Self::Core(selene_core::Error::Io { source: err, .. }) => io_kind(err),
            Self::Core(
                selene_core::Error::Http(_) | selene_core::Error::ChecksumMismatch { .. },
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

impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;

        if !matches!(self, Self::Cancelled | Self::SignInCancelled) {
            log::warn!("{}: {self}", self.kind());
        }
        let instance_id = match self {
            Self::PackInstall { instance_id, .. } => Some(instance_id),
            _ => None,
        };
        let mut state =
            serializer.serialize_struct("CommandError", 2 + usize::from(instance_id.is_some()))?;
        state.serialize_field("kind", self.kind())?;
        state.serialize_field("message", &self.to_string())?;
        if let Some(id) = instance_id {
            state.serialize_field("instanceId", id)?;
        }
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use selene_core::Error;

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
        ] {
            let value = serde_json::to_value(CommandError::from(error)).unwrap();
            assert_eq!(value["kind"], kind);
            assert!(value["message"].is_string());
        }
    }
}
