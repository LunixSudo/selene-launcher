use std::collections::HashSet;

use jiff::Timestamp;
use reqwest::Client;

use super::{Artifact, FABRIC, Hashes, LauncherMeta, Metadata, QUILT};
use crate::loader::needs_mappings;
use crate::manifest::{VersionEntry, VersionKind, VersionManifest};
use crate::{Error, Result, http, loader, maven};

pub(super) fn unmapped_release(entry: &VersionEntry) -> bool {
    entry.kind == VersionKind::Release && !needs_mappings(entry.release_time)
}

pub(super) fn unmapped_releases(manifest: &VersionManifest) -> impl Iterator<Item = &String> {
    manifest
        .versions
        .iter()
        .filter(|entry| unmapped_release(entry))
        .map(|entry| &entry.id)
}

pub(super) async fn mapped_games(client: &Client) -> Result<HashSet<String>> {
    let (hashed, intermediary) = tokio::try_join!(
        maven::versions(
            client,
            "https://maven.quiltmc.org/repository/release/org/quiltmc/hashed"
        ),
        maven::versions(
            client,
            "https://maven.fabricmc.net/net/fabricmc/intermediary"
        )
    )?;
    let hashed: HashSet<_> = hashed.into_iter().collect();
    let mapped: HashSet<_> = intermediary
        .into_iter()
        .filter(|version| hashed.contains(version))
        .collect();
    if mapped.is_empty() {
        return Err(Error::NoLoader);
    }
    Ok(mapped)
}

async fn artifact(client: &Client, repo: &str, name: String) -> Result<Artifact> {
    let path = loader::maven_path(&name).ok_or(Error::NoLoader)?;
    let sha1 = loader::library_checksum(client, &format!("{repo}{path}")).await?;
    Ok(Artifact {
        maven: name,
        file_size: None,
        hashes: Some(Hashes { sha1 }),
    })
}

pub(super) async fn resolve(
    client: &Client,
    game: &str,
    build: &str,
    released: Timestamp,
) -> Result<Metadata> {
    resolve_at(client, game, build, released, QUILT, FABRIC).await
}

async fn resolve_at(
    client: &Client,
    game: &str,
    build: &str,
    released: Timestamp,
    quilt: &str,
    fabric: &str,
) -> Result<Metadata> {
    if !maven::valid_version(game) || !maven::valid_version(build) {
        return Err(Error::NoLoader);
    }
    let url = format!("{quilt}org/quiltmc/quilt-loader/{build}/quilt-loader-{build}.json");
    let launcher_meta: LauncherMeta = http::index_json(client, &url).await?;
    let loader = artifact(client, quilt, format!("org.quiltmc:quilt-loader:{build}"));
    let (loader, hashed, intermediary) = if needs_mappings(released) {
        let (loader, hashed, intermediary) = tokio::try_join!(
            loader,
            artifact(client, quilt, format!("org.quiltmc:hashed:{game}")),
            artifact(client, fabric, format!("net.fabricmc:intermediary:{game}"))
        )?;
        (loader, Some(hashed), Some(intermediary))
    } else {
        (loader.await?, None, None)
    };
    Ok(Metadata {
        loader,
        hashed,
        intermediary,
        launcher_meta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_quilts_snapshot_boundary_in_utc() {
        assert!(needs_mappings("2025-12-15T23:59:59Z".parse().unwrap()));
        assert!(!needs_mappings("2025-12-16T00:00:00Z".parse().unwrap()));
        assert!(!needs_mappings(
            "2025-12-16T01:00:00+01:00".parse().unwrap()
        ));
        for invalid in ["", "..", "/path", "1.20?x", "1.2:tag", "a\\b"] {
            assert!(!maven::valid_version(invalid));
        }
    }

    #[tokio::test]
    async fn both_mapping_checksums_are_required_for_older_games() {
        let config = br#"{
            "libraries":{"common":[], "client":[], "server":[]},
            "mainClass":{"client":"a.Client","serverLauncher":"a.Server"}
        }"#;
        let hash = b"abcdeabcdeabcdeabcdeabcdeabcdeabcdeabcde";
        let base = crate::test_http::serve(&[
            (
                "/org/quiltmc/quilt-loader/0.30.2/quilt-loader-0.30.2.json",
                config,
            ),
            (
                "/org/quiltmc/quilt-loader/0.30.2/quilt-loader-0.30.2.jar.sha1",
                hash,
            ),
            ("/org/quiltmc/hashed/1.21.1/hashed-1.21.1.jar.sha1", hash),
            (
                "/net/fabricmc/intermediary/1.20.1/intermediary-1.20.1.jar.sha1",
                hash,
            ),
            ("/org/quiltmc/hashed/1.21.4/hashed-1.21.4.jar.sha1", hash),
            (
                "/net/fabricmc/intermediary/1.21.4/intermediary-1.21.4.jar.sha1",
                hash,
            ),
        ])
        .await;
        let repo = format!("{base}/");
        let client = Client::builder().no_proxy().build().unwrap();
        let old = "2024-12-03T00:00:00Z".parse().unwrap();
        let new = "2026-03-24T00:00:00Z".parse().unwrap();
        for missing in ["1.20.1", "1.21.1"] {
            assert!(
                resolve_at(&client, missing, "0.30.2", old, &repo, &repo)
                    .await
                    .is_err()
            );
        }
        let record = resolve_at(&client, "1.21.4", "0.30.2", old, &repo, &repo)
            .await
            .unwrap();
        let (entry, libs) = record.server_components();
        assert_eq!(entry, "a.Server");
        assert_eq!(libs[1].name, "org.quiltmc:hashed:1.21.4");
        assert_eq!(libs[2].name, "net.fabricmc:intermediary:1.21.4");
        assert!(libs.iter().all(|lib| lib.sha1.is_some()));
        let record = resolve_at(&client, "26.1", "0.30.2", new, &repo, &repo)
            .await
            .unwrap();
        assert_eq!(record.client_profile("26.1", 25).libraries.len(), 1);
    }

    #[tokio::test]
    #[ignore = "compares live Quilt Meta records with the two official Maven repositories"]
    async fn live_quilt_maven_profiles() {
        let client = http::client().unwrap();
        let manifest = VersionManifest::fetch(&client).await.unwrap();
        let mut builds = mapped_games(&client).await.unwrap();
        builds.extend(unmapped_releases(&manifest).cloned());
        let build = "0.30.2";
        for game in ["1.20.1", "1.21.4", "26.4", "26.4.1"] {
            assert!(builds.contains(game));
            let released = manifest.get(game).unwrap().release_time;
            let record = resolve(&client, game, build, released).await.unwrap();
            let url = format!("{}/versions/loader/{game}/{build}", loader::QUILT_META_URL);
            let reference: Metadata = http::get_json(&client, &url).await.unwrap();
            assert_eq!(
                record.launcher_meta.main_class.client,
                reference.launcher_meta.main_class.client
            );
            assert_eq!(
                record.launcher_meta.main_class.server_launcher,
                reference.launcher_meta.main_class.server_launcher
            );
            let coordinates = |libs: &[loader::MavenLibrary]| {
                libs.iter()
                    .map(|lib| (lib.name.clone(), lib.url.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                coordinates(&record.launcher_meta.libraries.client),
                coordinates(&reference.launcher_meta.libraries.client)
            );
            let (_, actual) = record.server_components();
            let (_, expected) = reference.server_components();
            assert_eq!(coordinates(&actual), coordinates(&expected));
            for (file, official) in actual.iter().zip(&expected) {
                if official.sha1.is_some() {
                    assert_eq!(file.sha1, official.sha1);
                }
            }
            eprintln!("{game} Quilt {build} matches both profiles");
        }
    }
}
