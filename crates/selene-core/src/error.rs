use std::io;
use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("request failed: {0}")]
    Http(#[source] reqwest::Error),

    #[error("download from {origin} stopped after {received} bytes: {source}")]
    DownloadInterrupted {
        origin: String,
        received: u64,
        total: Option<u64>,
        exhausted: bool,
        #[source]
        source: reqwest::Error,
    },

    #[error("service requested a delay of {0:?} before retrying")]
    RetryAfter(std::time::Duration),

    #[error("invalid service URL: {0}")]
    InvalidUrl(#[from] url::ParseError),

    #[error("the download stalled at startup")]
    SourceStalled,

    #[error("no download sources available")]
    NoDownloadSources,

    #[error("system random generator unavailable: {0}")]
    Random(getrandom::Error),

    #[error("invalid json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("checksum mismatch for {url}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        url: String,
        expected: String,
        actual: String,
    },

    #[error("{url} sent {reason} instead of the file")]
    NotTheFile { url: String, reason: &'static str },

    #[error("java runtime `{component}` is not available for {platform}")]
    JavaUnavailable { component: String, platform: String },

    #[error("java not found at {}", .0.display())]
    JavaNotFound(PathBuf),

    #[error("invalid Java arguments")]
    InvalidJavaArgs,

    #[error("invalid NBT data: {0}")]
    Nbt(#[from] fastnbt::error::Error),

    #[error("unknown instance {0}")]
    UnknownInstance(String),

    #[error("the modpack installation is incomplete")]
    PackIncomplete,

    #[error("this instance has no mod loader")]
    NoLoader,

    #[error("data packs need a world to go into")]
    NoWorld,

    #[error("invalid multiplayer server list")]
    InvalidServerList,

    #[error("the multiplayer server list has changed on disk")]
    ServerListChanged,

    #[error("the selected world, backup or screenshot has changed on disk")]
    SaveChanged,

    #[error("an add-on changed on disk or its destination is already occupied")]
    ContentChanged,

    #[error("invalid or unsupported ZIP archive")]
    InvalidArchive,

    #[error("no version of this mod runs on this instance")]
    NoCompatibleVersion,

    #[error("CurseForge is unavailable in this build")]
    CurseForgeUnavailable,

    #[error("not a valid modpack: {0}")]
    InvalidPack(String),

    #[error("the {0} mod loader is not supported yet")]
    UnsupportedLoader(String),

    #[error("the mod loader installer failed:\n{0}")]
    LoaderInstaller(String),

    #[error("not a Minecraft skin: expected a 64x64 or 64x32 PNG")]
    InvalidSkin,

    #[error("local server: {0}")]
    Server(&'static str),

    #[error("this platform is not supported")]
    UnsupportedPlatform,

    #[error(transparent)]
    Auth(#[from] crate::auth::AuthError),
}

impl From<reqwest::Error> for Error {
    fn from(mut error: reqwest::Error) -> Self {
        // Signed download URLs can linger in logs and support reports after the request ends.
        if let Some(url) = error.url_mut() {
            url.set_query(None);
            url.set_fragment(None);
            let _ = url.set_password(None);
            let _ = url.set_username("");
        }
        Self::Http(error)
    }
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
