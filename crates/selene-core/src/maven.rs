use reqwest::Client;
use serde::Deserialize;

use crate::{Error, Result, http};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    group_id: String,
    artifact_id: String,
    versioning: Versioning,
}

#[derive(Deserialize)]
struct Versioning {
    versions: Versions,
}

#[derive(Deserialize)]
struct Versions {
    #[serde(rename = "version")]
    entries: Vec<String>,
}

pub(crate) async fn versions(client: &Client, artifact_url: &str) -> Result<Vec<String>> {
    let url = format!("{artifact_url}/maven-metadata.xml");
    http::metadata_from(client, http::sources_for(&url), |bytes| {
        parse(&bytes, artifact_url).ok_or_else(|| Error::NotTheFile {
            url: artifact_url.to_owned(),
            reason: "invalid Maven metadata",
        })
    })
    .await
}

pub(crate) fn parse(bytes: &[u8], artifact_url: &str) -> Option<Vec<String>> {
    let xml = str::from_utf8(bytes).ok()?;
    let metadata: Metadata = quick_xml::de::from_str(xml).ok()?;
    let group = metadata.group_id.replace('.', "/");
    let artifact = metadata.artifact_id;
    if !artifact_url.ends_with(&format!("/{group}/{artifact}")) {
        return None;
    }
    let mut entries = metadata.versioning.versions.entries;
    if group == "net/fabricmc" && artifact == "intermediary" {
        // The 2019 display names in this index have no corresponding Quilt mappings.
        entries.retain(|version| !version.contains(' '));
    }
    if entries.is_empty() {
        return None;
    }
    entries
        .iter()
        .all(|version| valid_version(version))
        .then_some(entries)
}

pub(crate) fn valid_version(version: &str) -> bool {
    version.starts_with(|c: char| c.is_ascii_alphanumeric())
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+_".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARTIFACT: &str = "https://example.org/releases/net/neoforged/neoforge";
    const INDEX: &str = "<metadata>
      <groupId>net.neoforged</groupId>
      <artifactId>neoforge</artifactId>
      <version>project</version>
      <versioning>
        <latest>21.1.2</latest>
        <versions>
          <version>21.1.1</version>
          <version>21.1.2</version>
        </versions>
      </versioning>
    </metadata>";

    #[test]
    fn reads_only_versions_in_the_maven_list() {
        assert_eq!(
            parse(INDEX.as_bytes(), ARTIFACT).unwrap(),
            ["21.1.1", "21.1.2"]
        );
    }

    #[test]
    fn old_minecraft_display_names_do_not_hide_the_intermediary_index() {
        let url = "https://maven.fabricmc.net/net/fabricmc/intermediary";
        let index = INDEX
            .replace("net.neoforged", "net.fabricmc")
            .replace("neoforge", "intermediary")
            .replace(
                "21.1.1",
                "1.14 Pre-Release 3</version><version>3D Shareware v1.34",
            )
            .replace("21.1.2", "1.21.4");
        assert_eq!(parse(index.as_bytes(), url).unwrap(), ["1.21.4"]);
        let wrong = index.replace("1.21.4", "1.21/4");
        assert!(parse(wrong.as_bytes(), url).is_none());
        let release = INDEX.replace("21.1.1", "1.14 Pre-Release 3");
        assert!(parse(release.as_bytes(), ARTIFACT).is_none());
    }

    #[test]
    fn rejects_a_cut_off_maven_list() {
        let partial = INDEX.split_once("21.1.2</version>").unwrap().0;
        assert!(parse(partial.as_bytes(), ARTIFACT).is_none());
    }

    #[test]
    fn ignores_another_artifact_and_invalid_versions() {
        assert!(parse(INDEX.as_bytes(), "https://example.org/net/neoforged/forge").is_none());
        for malformed in ["", " ", "v1/2", "1.21.1?"] {
            let xml = INDEX.replace("21.1.1", malformed);
            assert!(parse(xml.as_bytes(), ARTIFACT).is_none());
        }
    }
}
