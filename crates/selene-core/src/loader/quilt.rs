use std::time::Duration;

use jiff::Timestamp;
use reqwest::Client;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::{MavenLibrary, VersionPatch};
use crate::version::{Argument, Arguments};
use crate::{Error, Result, http};

mod games;
mod maven;
mod versions;

pub(crate) use games::supported_games;
pub(super) use versions::releases;

const PROBE_DELAY: Duration = Duration::from_millis(350);
const QUILT: &str = "https://maven.quiltmc.org/repository/release/";
const FABRIC: &str = "https://maven.fabricmc.net/";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Metadata {
    loader: Artifact,
    hashed: Option<Artifact>,
    intermediary: Option<Artifact>,
    launcher_meta: LauncherMeta,
}

#[derive(Deserialize)]
struct Artifact {
    maven: String,
    file_size: Option<u64>,
    hashes: Option<Hashes>,
}

#[derive(Deserialize)]
struct Hashes {
    sha1: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LauncherMeta {
    libraries: Libraries,
    main_class: MainClass,
}

#[derive(Deserialize)]
struct Libraries {
    common: Vec<MavenLibrary>,
    client: Vec<MavenLibrary>,
    #[serde(default)]
    server: Vec<MavenLibrary>,
}

#[derive(Deserialize)]
struct MainClass {
    client: String,
    #[serde(default, rename = "serverLauncher")]
    server_launcher: String,
}

#[derive(Clone, Copy)]
enum Side {
    Client,
    Server,
}

impl Artifact {
    fn library(self, repository: &str) -> MavenLibrary {
        MavenLibrary {
            name: self.maven,
            url: repository.to_owned(),
            sha1: self.hashes.map(|h| h.sha1),
            size: self.file_size,
        }
    }
}

/// The official version record includes hashes the generated profile leaves out.
pub(crate) async fn fill_quilt_hashes(
    client: &Client,
    url: &str,
    libraries: &mut [MavenLibrary],
) -> bool {
    let needs_record = libraries.iter().any(|lib| {
        lib.sha1.is_none()
            && (lib.name.starts_with("org.quiltmc:quilt-loader:")
                || lib.name.starts_with("org.quiltmc:hashed:"))
            && lib
                .jar_url()
                .as_deref()
                .and_then(super::pinned_checksum)
                .is_none()
    });
    let mut filled = false;
    if needs_record
        && let Ok(Ok(record)) = tokio::time::timeout(
            Duration::from_secs(5),
            http::get_json::<Metadata>(client, url),
        )
        .await
    {
        for artifact in [Some(record.loader), record.hashed].into_iter().flatten() {
            let Some(hashes) = artifact.hashes else {
                continue;
            };
            if hashes.sha1.len() == 40
                && hashes.sha1.bytes().all(|b| b.is_ascii_hexdigit())
                && let Some(library) = libraries.iter_mut().find(|lib| {
                    lib.sha1.is_none()
                        && lib.name == artifact.maven
                        && lib.url.trim_end_matches('/') == QUILT.trim_end_matches('/')
                })
            {
                library.sha1 = Some(hashes.sha1);
                library.size = library.size.or(artifact.file_size);
                filled = true;
            }
        }
    }
    super::fill_hashes(client, libraries).await || filled
}

fn index_error(error: Error) -> Error {
    match error {
        Error::Http(err)
            if matches!(
                err.status(),
                Some(reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::FORBIDDEN)
            ) =>
        {
            Error::NoLoader
        }
        error => error,
    }
}

pub(super) async fn prefer_meta<T>(
    primary: impl Future<Output = Result<T>>,
    alternate: impl Future<Output = Result<T>>,
    delay: Duration,
) -> Result<T> {
    tokio::pin!(primary, alternate);
    let response = if let Ok(response) = tokio::time::timeout(delay, &mut primary).await {
        response
    } else {
        tokio::select! {
            response = &mut primary => response,
            result = &mut alternate => return match result {
                Ok(value) => Ok(value),
                Err(error) => match primary.await {
                    Err(Error::NoLoader) => Err(error),
                    result => result,
                },
            },
        }
    };
    match response {
        Err(Error::NoLoader) => alternate.await,
        Err(err) if http::can_try_alternate_metadata(&err) => match alternate.await {
            // A missing alternate alone doesn't tell us whether the version is supported.
            Err(Error::NoLoader) => Err(err),
            result => result,
        },
        result => result,
    }
}

impl Metadata {
    pub(crate) async fn profile<P: DeserializeOwned, T>(
        client: &Client,
        game: &str,
        build: &str,
        released: Option<Timestamp>,
        sources: Vec<String>,
        from_record: impl Fn(Self) -> P,
        validate: impl Fn(P) -> Result<T>,
    ) -> Result<T> {
        let remote = http::metadata_from(client, sources, |bytes| {
            let profile = serde_json::from_slice::<Self>(&bytes)
                .map(&from_record)
                .or_else(|_| serde_json::from_slice::<P>(&bytes))?;
            validate(profile)
        });
        let Some(released) = released else {
            return remote.await;
        };
        let alternate = async {
            let record = Box::pin(maven::resolve(client, game, build, released)).await?;
            validate(from_record(record))
        };
        prefer_meta(remote, alternate, Duration::from_secs(2)).await
    }

    fn components(self, side: Side) -> (String, Vec<MavenLibrary>) {
        let Libraries {
            mut common,
            client,
            server,
        } = self.launcher_meta.libraries;
        let main = self.launcher_meta.main_class;
        let (entry, extra) = match side {
            Side::Client => (main.client, client),
            Side::Server => (main.server_launcher, server),
        };
        common.extend(extra);
        common.push(self.loader.library(QUILT));
        if let Some(hashed) = self.hashed {
            common.push(hashed.library(QUILT));
        }
        if let Some(intermediary) = self.intermediary {
            common.push(intermediary.library(FABRIC));
        }
        (entry, common)
    }

    pub(crate) fn server_components(self) -> (String, Vec<MavenLibrary>) {
        self.components(Side::Server)
    }

    /// Quilt Meta v3 may list coordinates before profile/json is ready. Match the library order and
    /// JVM flags from `LauncherProfileCollectorV3`.
    pub(super) fn client_profile(self, game: &str, java: u32) -> VersionPatch {
        let (main_class, libraries) = self.components(Side::Client);
        let jvm = if java >= 17 {
            vec![
                Argument::Plain("-XX:+UnlockDiagnosticVMOptions".into()),
                Argument::Plain("-XX:-UseBASE64Intrinsics".into()),
            ]
        } else {
            Vec::new()
        };
        VersionPatch {
            inherits_from: game.to_owned(),
            main_class,
            arguments: Some(Arguments {
                game: Vec::new(),
                jvm,
            }),
            libraries,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::loader::{Loader, LoaderVersion, load_profile};

    #[tokio::test]
    async fn a_broken_maven_response_does_not_cancel_a_slow_profile() {
        let slow = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok(1)
        };
        let response = prefer_meta(slow, async { Err(Error::NoLoader) }, Duration::ZERO).await;
        assert_eq!(response.unwrap(), 1);
        let response = prefer_meta(std::future::pending(), async { Ok(2) }, Duration::ZERO).await;
        assert_eq!(response.unwrap(), 2);
    }

    #[tokio::test]
    async fn a_missing_alternate_does_not_turn_an_outage_into_an_unsupported_game() {
        let response = prefer_meta::<u8>(
            async { Err(Error::SourceStalled) },
            async { Err(Error::NoLoader) },
            Duration::from_secs(1),
        )
        .await;
        assert!(matches!(response, Err(Error::SourceStalled)));
    }

    #[tokio::test]
    async fn a_definitive_result_does_not_request_a_second_profile() {
        let response =
            prefer_meta(async { Ok(1) }, async { panic!() }, Duration::from_secs(1)).await;
        assert_eq!(response.unwrap(), 1);
        let wait = Duration::from_secs(60);
        let response = prefer_meta::<u8>(
            async { Err(Error::RetryAfter(wait)) },
            async { panic!() },
            Duration::from_secs(1),
        )
        .await;
        assert!(matches!(response, Err(Error::RetryAfter(delay)) if delay == wait));
    }

    fn metadata() -> serde_json::Value {
        json!({
            "loader": {
                "maven": "org.quiltmc:quilt-loader:0.30.2",
                "file_size": 1024,
                "hashes": { "sha1": "a".repeat(40) }
            },
            "launcherMeta": {
                "libraries": {
                    "common": [{"name": "a:b:1", "url": FABRIC, "sha1": "b".repeat(40)}],
                    "client": [{"name": "a:c:1", "url": FABRIC, "sha1": "c".repeat(40)}],
                    "server": [{"name": "a:d:1", "url": FABRIC}]
                },
                "mainClass": { "client": "client.Entry", "server": "server.Entry" }
            }
        })
    }

    #[tokio::test]
    async fn repairs_an_unrelated_cache_when_only_the_version_record_exists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quilt.json");
        let loader = LoaderVersion {
            loader: Loader::Quilt,
            version: "0.30.2".into(),
        };
        let record = metadata().to_string();
        let base = crate::test_http::serve(&[("/selected", record.as_bytes())]).await;
        let client = crate::http::client().unwrap();
        let wrong_game = serde_json::from_value::<Metadata>(metadata())
            .unwrap()
            .client_profile("26.1", 25);
        tokio::fs::write(&path, serde_json::to_vec(&wrong_game).unwrap())
            .await
            .unwrap();
        let url = format!("{base}/selected");
        let profile = load_profile(&client, &loader, "26.4.1", 25, None, &url, &path)
            .await
            .unwrap();
        assert_eq!(profile.main_class, "client.Entry");
        assert_eq!(profile.libraries.len(), 3);
        assert_eq!(profile.libraries[2].size, Some(1024));
        assert_eq!(profile.arguments.unwrap().jvm.len(), 2);

        let cached = load_profile(&client, &loader, "26.4.1", 25, None, &base, &path)
            .await
            .unwrap();
        assert!(cached.matches(&loader, "26.4.1"));
        assert_eq!(cached.libraries[2].sha1, Some("a".repeat(40)));
    }

    #[tokio::test]
    async fn repairs_missing_hashes_in_an_existing_profile_from_the_selected_build() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quilt.json");
        let loader = LoaderVersion {
            loader: Loader::Quilt,
            version: "0.30.2".into(),
        };
        let mut data = metadata();
        data["hashed"] = json!({
            "maven": "org.quiltmc:hashed:1.99.9",
            "file_size": 1025,
            "hashes": { "sha1": "d".repeat(40) }
        });
        let mut cached = serde_json::from_value::<Metadata>(data.clone())
            .unwrap()
            .client_profile("1.99.9", 21);
        for lib in &mut cached.libraries[2..] {
            lib.sha1 = None;
            lib.size = None;
        }
        tokio::fs::write(&path, serde_json::to_vec(&cached).unwrap())
            .await
            .unwrap();
        let record = data.to_string();
        let base = crate::test_http::serve(&[("/selected", record.as_bytes())]).await;
        let client = Client::builder().no_proxy().build().unwrap();
        let url = format!("{base}/selected");
        let profile = load_profile(&client, &loader, "1.99.9", 21, None, &url, &path)
            .await
            .unwrap();
        assert_eq!(profile.libraries[2].sha1, Some("a".repeat(40)));
        assert_eq!(profile.libraries[3].size, Some(1025));
        assert_eq!(profile.libraries[3].sha1, Some("d".repeat(40)));
        let saved: VersionPatch =
            serde_json::from_slice(&tokio::fs::read(path).await.unwrap()).unwrap();
        assert_eq!(saved.libraries[3].sha1, profile.libraries[3].sha1);
    }

    #[tokio::test]
    async fn repairs_known_libraries_without_waiting_for_a_remote_record() {
        let client = Client::builder().no_proxy().build().unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/version", listener.local_addr().unwrap());
        let mut data = metadata();
        data["hashed"] = json!({"maven": "org.quiltmc:hashed:1.21.1"});
        let mut profile = serde_json::from_value::<Metadata>(data)
            .unwrap()
            .client_profile("1.21.1", 21);
        profile.libraries[2].sha1 = None;
        let filled = tokio::time::timeout(
            Duration::from_secs(1),
            fill_quilt_hashes(&client, &url, &mut profile.libraries),
        )
        .await
        .unwrap();
        assert!(filled);
        assert!(futures_util::poll!(Box::pin(listener.accept())).is_pending());
        assert_eq!(
            profile.libraries[2].sha1.as_deref(),
            Some("6d9a96b5d366ea2d7c008a182c5148080dadfacb")
        );
        assert_eq!(
            profile.libraries[3].sha1.as_deref(),
            Some("e59c4e7437e552b55ac3736c64b796aee36b9f98")
        );
    }

    #[tokio::test]
    #[ignore = "Downloads a Quilt profile and its mapping JAR without launching Java"]
    async fn live_quilt_mapping_download() {
        use crate::download::Artifact;

        let dir = tempfile::tempdir().unwrap();
        let client = http::client().unwrap();
        let loader = LoaderVersion {
            loader: Loader::Quilt,
            version: "0.30.2".into(),
        };
        let game = "1.21.1";
        let url = format!(
            "{}/versions/loader/{game}/{}",
            crate::loader::QUILT_META_URL,
            loader.version
        );
        let path = dir.path().join("quilt.json");
        let started = std::time::Instant::now();
        let profile = load_profile(&client, &loader, game, 21, None, &url, &path)
            .await
            .unwrap();
        eprintln!("Cold profile: {:?}", started.elapsed());
        let lib = profile
            .libraries
            .iter()
            .find(|lib| lib.name == "org.quiltmc:hashed:1.21.1")
            .unwrap();
        let digest = lib.sha1.as_deref().unwrap();
        assert_eq!(digest, "e59c4e7437e552b55ac3736c64b796aee36b9f98");
        let id = crate::loader::maven_path(&lib.name).unwrap();
        let sources = http::file_sources(&format!("{QUILT}{id}"), true);
        let jar = dir.path().join("hashed.jar");
        let transfer = std::time::Instant::now();
        let mut first = None;
        Artifact::exact(&jar, 913_310, digest)
            .fetch::<sha1::Sha1>(&client, &sources, |_| {
                first.get_or_insert_with(|| transfer.elapsed());
            })
            .await
            .unwrap();
        eprintln!(
            "First progress: {:?}, verified: {:?}",
            first.unwrap(),
            transfer.elapsed()
        );
        assert_eq!(
            crate::download::sha1_bytes(&std::fs::read(jar).unwrap()),
            digest
        );
        let cached = std::time::Instant::now();
        load_profile(&client, &loader, game, 21, None, &url, &path)
            .await
            .unwrap();
        eprintln!("Cached profile: {:?}", cached.elapsed());
        let next = "1.21.4";
        let target = url.replace(game, next);
        let another = std::time::Instant::now();
        let other = load_profile(
            &client,
            &loader,
            next,
            21,
            None,
            &target,
            &dir.path().join("next.json"),
        )
        .await
        .unwrap();
        eprintln!("Shared libraries, different game: {:?}", another.elapsed());
        assert!(other.libraries.iter().all(|lib| lib.sha1.is_some()));
        assert!(
            other
                .libraries
                .iter()
                .any(|lib| lib.name == "org.quiltmc:hashed:1.21.4")
        );
    }

    #[test]
    fn server_libraries_are_selected_without_including_client_entries() {
        let mut data = metadata();
        data["launcherMeta"]["mainClass"]["serverLauncher"] = json!("server.Launcher");
        let record = serde_json::from_value::<Metadata>(data).unwrap();
        let (main, libraries) = record.server_components();
        assert_eq!(main, "server.Launcher");
        let names = libraries
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["a:b:1", "a:d:1", "org.quiltmc:quilt-loader:0.30.2"]);
    }

    #[test]
    fn rejects_a_profile_with_mixed_game_mappings_or_loader_builds() {
        let loader = LoaderVersion {
            loader: Loader::Quilt,
            version: "0.30.2".into(),
        };
        let mut profile = serde_json::from_value::<Metadata>(metadata())
            .unwrap()
            .client_profile("1.21.4", 21);
        assert!(profile.matches(&loader, "1.21.4"));
        for name in [
            "org.quiltmc:hashed:1.20.1",
            "net.fabricmc:intermediary:1.21.3",
            "org.quiltmc:quilt-loader:0.30.1",
            "org.quiltmc:quilt-loader:0.30.2",
        ] {
            let mut other = profile.libraries[0].clone();
            other.name = name.into();
            profile.libraries.push(other);
            assert!(!profile.matches(&loader, "1.21.4"));
            profile.libraries.pop();
        }
    }

    #[test]
    fn keeps_mapping_order_and_legacy_java_compatibility() {
        let mut data = metadata();
        data["hashed"] = json!({"maven": "org.quiltmc:hashed:1.16.5"});
        data["intermediary"] = json!({"maven": "net.fabricmc:intermediary:1.16.5"});
        let profile = serde_json::from_value::<Metadata>(data)
            .unwrap()
            .client_profile("1.16.5", 8);
        let names = profile
            .libraries
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                "a:b:1",
                "a:c:1",
                "org.quiltmc:quilt-loader:0.30.2",
                "org.quiltmc:hashed:1.16.5",
                "net.fabricmc:intermediary:1.16.5",
            ]
        );
        assert_eq!(profile.libraries[3].url, QUILT);
        assert_eq!(profile.libraries[4].url, FABRIC);
        assert_eq!(profile.arguments.unwrap().jvm.len(), 0);
    }
}
