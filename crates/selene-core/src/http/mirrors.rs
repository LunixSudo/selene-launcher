use super::{Only, fallback_of, is_down, mirrors_of, only};

pub(super) const MODRINTH: &str = "https://launcher-meta.modrinth.com/maven/";
const QUILT: &str = "https://maven.quiltmc.org/repository/release/";
const FABRIC: &str = "https://maven.fabricmc.net/";
const CENTRAL: &str = "https://repo.maven.apache.org/maven2/";

pub(crate) fn quilt_library(url: &str) -> bool {
    url.strip_prefix(QUILT)
        .and_then(|path| path.strip_prefix("org/quiltmc/"))
        .is_some_and(public_jar)
}

pub(crate) fn cacheable_library(url: &str) -> bool {
    url.len() <= 512
        && !url.contains("-SNAPSHOT")
        && (quilt_library(url) || url.strip_prefix(FABRIC).is_some_and(public_jar))
}

fn public_jar(path: &str) -> bool {
    path.strip_suffix(".jar").is_some()
        && path.split('/').all(|segment| {
            !matches!(segment, "" | "." | "..")
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-+_".contains(&b))
        })
}

fn central_path(url: &str) -> Option<&str> {
    let path = [
        "https://maven.neoforged.net/releases/",
        "https://maven.minecraftforge.net/",
    ]
    .into_iter()
    .find_map(|prefix| url.strip_prefix(prefix))?;
    let private = [
        "net/neoforged/",
        "net/minecraftforge/",
        "net/minecraft/",
        "cpw/",
        "de/oceanlabs/",
    ];
    (public_jar(path) && !private.iter().any(|group| path.starts_with(group))).then_some(path)
}

fn maven_copies(url: &str, copies: &mut Vec<String>) {
    if let Some(path) = central_path(url) {
        let central = format!("{CENTRAL}{path}");
        copies.extend(mirrors_of(&central));
        copies.push(central);
    }
    if let Some(path) = url.strip_prefix(QUILT)
        && quilt_library(url)
        && !path.starts_with("org/quiltmc/quilt-installer/")
    {
        copies.push(format!("{MODRINTH}{path}"));
    }
    if let Some(path) = url.strip_prefix(FABRIC).filter(|path| public_jar(path)) {
        if path.starts_with("org/ow2/asm/") {
            copies.push(format!("{CENTRAL}{path}"));
        }
        if path.starts_with("org/ow2/asm/") || path.starts_with("net/fabricmc/") {
            copies.push(format!("{MODRINTH}{path}"));
        }
    }
}

/// A mirror can provide the file. The checksum used to verify it must come from another source.
pub(crate) fn file_sources(url: &str, checked: bool) -> Vec<String> {
    if url.contains(['?', '#', '\\']) {
        return vec![url.to_owned()];
    }
    let mut sources = vec![url.to_owned()];
    sources.extend(mirrors_of(url));
    if checked && only() != Some(Only::Official) {
        let mut copies = Vec::new();
        maven_copies(url, &mut copies);
        copies.extend(fallback_of(url));
        return with_copies(sources, copies);
    }
    with_copies(sources, [])
}

pub(crate) fn with_copies(
    mut sources: Vec<String>,
    copies: impl IntoIterator<Item = String>,
) -> Vec<String> {
    if only() != Some(Only::Official) {
        let official = sources.len();
        sources.extend(copies);
        if only() == Some(Only::Fallbacks) && sources.len() > official {
            sources.drain(..official);
        }
    }
    if sources.len() > 1 {
        sources.sort_by_key(|source| is_down(source));
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{fallbacks_only, official_only};

    #[tokio::test]
    async fn quilt_copies_need_a_digest_and_respect_the_requested_source() {
        let path = "org/quiltmc/quilt-json5/1.0.4+final/quilt-json5-1.0.4+final.jar";
        let url = format!("{QUILT}{path}");
        let copy = format!("{MODRINTH}{path}");
        assert_eq!(file_sources(&url, true), [&url, &copy].map(String::as_str));
        assert_eq!(file_sources(&url, false), [url.as_str()]);
        assert_eq!(
            official_only(async { file_sources(&url, true) }).await,
            [url]
        );
        assert_eq!(
            fallbacks_only(async { file_sources(&format!("{QUILT}{path}"), true) }).await,
            [copy]
        );
    }

    #[test]
    fn private_and_non_artifact_paths_stay_on_the_requested_server() {
        for url in [
            format!("{QUILT}org/quiltmc/loader.jar.sha1"),
            format!("{QUILT}org/quiltmc/loader.jar?token=private"),
            format!("{QUILT}org/quiltmc/%2e%2e/loader.jar"),
            format!("{QUILT}org/quiltmc/quilt-installer/1/installer.jar"),
            format!("{QUILT}org/example/lib.jar"),
            format!("{FABRIC}net/fabricmc/loader.jar?token=private"),
            "https://cdn.modrinth.com/data/file.jar?key=private".to_owned(),
            "https://maven.quiltmc.org.example.com/repository/release/org/quiltmc/a.jar".to_owned(),
        ] {
            assert_eq!(file_sources(&url, true), [url]);
        }
    }

    #[test]
    fn only_checked_third_party_forge_libraries_use_maven_central() {
        let suffix = "org/ow2/asm/asm/9.8/asm-9.8.jar";
        for root in [
            "https://maven.neoforged.net/releases/",
            "https://maven.minecraftforge.net/",
        ] {
            let url = format!("{root}{suffix}");
            let sources = file_sources(&url, true);
            assert!(sources.contains(&format!("https://repo1.maven.org/maven2/{suffix}")));
            assert!(sources.contains(&format!("{CENTRAL}{suffix}")));
            assert!(
                !file_sources(&url, false)
                    .iter()
                    .any(|s| s.contains("/maven2/"))
            );
            for path in [
                "net/neoforged/fancymodloader/a.jar",
                "net/minecraftforge/forge/a.jar",
                "org/ow2/../a.jar",
            ] {
                assert!(central_path(&format!("{root}{path}")).is_none());
            }
        }
        assert!(central_path("https://libraries.minecraft.net/org/ow2/asm/a.jar").is_none());
    }

    #[test]
    fn fabric_copies_preserve_the_artifact_and_do_not_supply_checksums() {
        let path = "org/ow2/asm/asm/9.10.1/asm-9.10.1.jar";
        let url = format!("{FABRIC}{path}");
        let sources = file_sources(&url, true);
        assert!(sources.contains(&format!("{CENTRAL}{path}")));
        assert!(sources.contains(&format!("{MODRINTH}{path}")));
        assert!(sources.iter().all(|s| s.ends_with(path)));
        assert_eq!(file_sources(&url, false).len(), 3);
    }
}
