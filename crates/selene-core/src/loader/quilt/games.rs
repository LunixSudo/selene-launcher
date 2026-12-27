use std::collections::HashSet;

use reqwest::Client;
use serde::Deserialize;

use super::{PROBE_DELAY, index_error, maven, prefer_meta};
use crate::loader::{QUILT_META_URL, index::Index};
use crate::manifest::{VersionEntry, VersionManifest};
use crate::{Error, Result, http};

const VERSION_COPY: &str = "https://launcher-meta.modrinth.com/quilt/v1/manifest.json";

#[derive(Deserialize)]
struct Game {
    #[serde(alias = "id")]
    version: String,
    stable: bool,
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(rename = "gameVersions")]
    games: Vec<Game>,
}

fn stable_games(bytes: &[u8]) -> Result<HashSet<String>> {
    let games: Vec<Game> = match serde_json::from_slice(bytes) {
        Ok(games) => games,
        Err(_) => serde_json::from_slice::<Manifest>(bytes)?.games,
    };
    let stable: HashSet<_> = games
        .into_iter()
        .filter(|game| game.stable)
        .map(|game| game.version)
        .collect();
    if stable.is_empty() {
        return Err(Error::NoLoader);
    }
    Ok(stable)
}

async fn mapped_games() -> Result<HashSet<String>> {
    static MAPPED: Index<HashSet<String>> = Index::new();
    MAPPED
        .get(false, async {
            let fresh = http::fresh_client()?;
            Box::pin(maven::mapped_games(&fresh)).await
        })
        .await
}

pub(crate) async fn supported_games(
    client: &Client,
    manifest: &VersionManifest,
) -> Result<HashSet<String>> {
    let url = format!("{QUILT_META_URL}/versions/game");
    let sources = http::with_copies(vec![url], [VERSION_COPY.to_owned()]);
    let listed = async {
        http::metadata_from(client, sources, |bytes| stable_games(&bytes))
            .await
            .map_err(index_error)
    };
    let mut supported = prefer_meta(Box::pin(listed), mapped_games(), PROBE_DELAY * 2).await?;
    // The game index can lag behind Mojang. Releases without mappings only need the loader.
    supported.extend(maven::unmapped_releases(manifest).cloned());
    Ok(supported)
}

pub(super) async fn missing_mappings(entry: &VersionEntry) -> bool {
    crate::loader::needs_mappings(entry.release_time)
        && mapped_games()
            .await
            .is_ok_and(|set| !set.contains(&entry.id))
}

pub(super) async fn supports_game(
    client: &Client,
    game: &str,
    entry: Option<&VersionEntry>,
) -> Result<bool> {
    if let Some(entry) = entry {
        return Ok(maven::unmapped_release(entry) || mapped_games().await?.contains(game));
    }

    let mapped = mapped_games().await;
    if mapped.as_ref().is_ok_and(|set| set.contains(game)) {
        return Ok(true);
    }
    let manifest = VersionManifest::fetch(client).await?;
    if maven::unmapped_releases(&manifest).any(|id| id == game) {
        return Ok(true);
    }
    mapped.map(|_| false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_lagging_game_list_only_gains_releases_that_need_no_mappings() {
        let manifest: VersionManifest = serde_json::from_str(r#"{
            "latest": { "release": "26.4.1", "snapshot": "26.4-pre-1" },
            "versions": [
                {"id":"26.4.1","type":"release","url":"","time":"2026-12-15T00:00:00Z","releaseTime":"2026-12-15T00:00:00Z","sha1":""},
                {"id":"26.4","type":"release","url":"","time":"2026-12-10T00:00:00Z","releaseTime":"2026-12-10T00:00:00Z","sha1":""},
                {"id":"26.4-pre-1","type":"snapshot","url":"","time":"2026-12-01T00:00:00Z","releaseTime":"2026-12-01T00:00:00Z","sha1":""},
                {"id":"1.12.2","type":"release","url":"","time":"2026-12-01T00:00:00Z","releaseTime":"2017-09-18T00:00:00Z","sha1":""}
            ]
        }"#).unwrap();
        let added: Vec<_> = maven::unmapped_releases(&manifest).collect();
        assert_eq!(added, ["26.4.1", "26.4"]);
        let client = Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:1").unwrap())
            .build()
            .unwrap();
        assert!(
            supports_game(&client, "26.4", manifest.get("26.4"))
                .await
                .unwrap()
        );
    }

    #[test]
    fn both_game_indexes_exclude_snapshots_and_reject_incomplete_lists() {
        let official = br#"[
            {"version":"1.21.4","stable":true}, {"version":"24w44a","stable":false}
        ]"#;
        let copy = br#"{"gameVersions":[
            {"id":"1.21.4","stable":true}, {"id":"24w44a","stable":false}
        ]}"#;
        for index in [&official[..], &copy[..]] {
            let versions = stable_games(index).unwrap();
            assert_eq!(versions, HashSet::from(["1.21.4".to_owned()]));
            assert!(stable_games(&index[..index.len() - 1]).is_err());
        }
        assert!(stable_games(br#"[{"version":"24w44a","stable":false}]"#).is_err());
    }
}
