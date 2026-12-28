use crate::java::RuntimeSource;
use crate::loader::{Loader, compare_versions, maven_path};
use crate::version::{Artifact, Library};

const MAVEN: &str = "https://repo.maven.apache.org/maven2";
const PRISM: &str = "https://files.prismlauncher.org/maven";
const FORGE: &str = "https://maven.minecraftforge.net";

struct Release {
    repo: &'static str,
    version: &'static str,
    sha1: &'static str,
    size: u64,
}

// Without this flag, these FML builds look for libraries inside the instance.
pub(crate) fn needs_library_directory(files: &[Library]) -> bool {
    files.iter().any(|lib| {
        matches!(
            lib.name.as_str(),
            "net.minecraftforge:fmlloader:1.20.3-49.0.1"
                | "net.minecraftforge:fmlloader:1.20.3-49.0.2"
                | "net.minecraftforge:fmlloader:1.20.4-49.0.3"
        )
    })
}

pub(super) fn runtime(game: &str, assets: &str, loader: Option<Loader>) -> RuntimeSource {
    match loader {
        // Java 8u51 rejects the mix of classes in the old client and loader jars.
        Some(Loader::ModLoader) => RuntimeSource::Vendor,
        Some(Loader::Forge) if assets == "pre-1.6" => RuntimeSource::Vendor,
        // Java 8u51 omits the ZIP timestamps that Forge expects from JarSplitter 1.1.0.
        Some(Loader::Forge) if matches!(game, "1.13.2" | "1.14.2" | "1.14.3") => {
            RuntimeSource::Vendor
        }
        // These Forge builds check Minecraft's signing certificate on startup.
        Some(Loader::Forge) if matches!(game, "1.6.1" | "1.6.2" | "1.6.4" | "1.7.2") => {
            RuntimeSource::Mojang
        }
        _ => RuntimeSource::Any,
    }
}

fn release(module: &str, version: &str, game: &str, loader: Option<Loader>) -> Option<Release> {
    if loader == Some(Loader::Forge) && module == "cpw.mods:modlauncher" {
        return match (game, version) {
            // Concurrent class loads can leave Minecraft stuck on the loading screen.
            ("1.15" | "1.15.1", "5.0.0-milestone.4") | ("1.15.2", "5.1.2") => Some(Release {
                repo: FORGE,
                version: "5.2.0",
                sha1: "129fdf838a7b8c123b6cbe7dc088b03756daed9f",
                size: 117_297,
            }),
            // These builds fail on recent Java 8 updates. Forge for 1.16.5 ships the fix.
            ("1.16.3", "8.0.6") | ("1.16.4", "8.0.9") => Some(Release {
                repo: FORGE,
                version: "8.1.3",
                sha1: "6d0bfd78e025a87d43985e30907aa9ecbc51b2d6",
                size: 126_747,
            }),
            _ => None,
        };
    }

    let artifact = module.strip_prefix("org.apache.logging.log4j:")?;
    let beta = version == "2.0-beta9";
    if !beta
        && (!version.starts_with("2.")
            || !version.split('.').all(|s| s.parse::<u32>().is_ok())
            || compare_versions(version, "2.17.1").is_ge())
    {
        return None;
    }

    // LaunchWrapper mods still call core.helpers, which Apache removed after beta 9.
    let helpers = beta && matches!(loader, Some(Loader::Forge | Loader::LiteLoader));
    let (repo, version, sha1, size) = match (artifact, helpers) {
        ("log4j-api", true) => (
            PRISM,
            "2.0-beta9-fixed",
            "b61eaf2e64d8b0277e188262a8b771bbfa1502b3",
            107_347,
        ),
        ("log4j-core", true) => (
            PRISM,
            "2.0-beta9-fixed",
            "677991ea2d7426f76309a73739cecf609679492c",
            677_588,
        ),
        ("log4j-api", false) => (
            MAVEN,
            "2.25.6",
            "89d781601debf0c6c8139ef18e57edcca60f86e5",
            349_916,
        ),
        ("log4j-core", false) => (
            MAVEN,
            "2.25.6",
            "a79239bdad7a07dc156cba61d4a85969fd98b14d",
            2_023_944,
        ),
        // Minecraft 1.17 through 1.19 still use SLF4J 1.8 beta.
        ("log4j-slf4j18-impl", false) => (
            MAVEN,
            "2.17.1",
            "ca499d751f4ddd8afb016ef698c30be0da1d09f7",
            21_268,
        ),
        _ => return None,
    };
    Some(Release {
        repo,
        version,
        sha1,
        size,
    })
}

pub(super) fn deduplicate_asm(files: &mut Vec<Library>, loader: Loader, extra: &[Library]) {
    // Older clients ship asm-all. Its classes conflict with the newer modules in Knot.
    if loader.is_historical()
        && extra
            .iter()
            .any(|lib| lib.name.starts_with("org.ow2.asm:asm:"))
    {
        files.retain(|lib| !lib.name.starts_with("org.ow2.asm:asm-all:"));
    }
}

pub(crate) fn replacement(
    name: &str,
    game: &str,
    loader: Option<Loader>,
) -> Option<(String, Artifact)> {
    let (module, version) = name.strip_suffix("@jar").unwrap_or(name).rsplit_once(':')?;
    let release = release(module, version, game, loader)?;
    let name = format!("{module}:{}", release.version);
    let path = maven_path(&name)?;
    let artifact = Artifact {
        url: format!("{}/{path}", release.repo),
        path: Some(path),
        sha1: release.sha1.to_owned(),
        size: release.size,
    };
    Some((name, artifact))
}

pub(super) fn apply(files: &mut [Library], game: &str, loader: Option<Loader>) {
    for lib in files {
        if let Some((name, artifact)) = replacement(&lib.name, game, loader) {
            lib.name = name;
            lib.downloads.artifact = Some(artifact);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(name: &str) -> Library {
        serde_json::from_value(serde_json::json!({ "name": name })).unwrap()
    }

    #[test]
    fn selects_java_by_the_loader_that_reads_the_client_jar() {
        use Loader::{Forge, LiteLoader, ModLoader, Ornithe};
        use RuntimeSource::{Any, Mojang, Vendor};

        for game in ["1.0", "1.3.1", "1.3.2", "1.4.7", "1.5.2"] {
            for loader in [ModLoader, Forge] {
                assert_eq!(runtime(game, "pre-1.6", Some(loader)), Vendor);
            }
        }
        for game in ["1.6.1", "1.6.2"] {
            assert_eq!(runtime(game, "legacy", Some(ModLoader)), Vendor);
        }
        for game in ["1.6.1", "1.6.2", "1.6.4", "1.7.2"] {
            assert_eq!(runtime(game, "legacy", Some(Forge)), Mojang);
        }
        for loader in [None, Some(LiteLoader), Some(Ornithe)] {
            assert_eq!(runtime("1.5.2", "pre-1.6", loader), Any);
        }
        for game in ["1.7.10", "1.12.2", "1.16.5", "26.4.1"] {
            assert_eq!(runtime(game, "legacy", Some(Forge)), Any);
        }
    }

    #[test]
    fn runs_jar_splitter_1_1_0_with_a_java_that_writes_zip_timestamps() {
        for game in ["1.13.2", "1.14.2", "1.14.3"] {
            assert_eq!(
                runtime(game, "1.14", Some(Loader::Forge)),
                RuntimeSource::Vendor
            );
            assert_eq!(
                runtime(game, "1.14", Some(Loader::Fabric)),
                RuntimeSource::Any
            );
            assert_eq!(runtime(game, "1.14", None), RuntimeSource::Any);
        }
        assert_eq!(
            runtime("1.14.4", "1.14", Some(Loader::Forge)),
            RuntimeSource::Any
        );
    }

    #[test]
    fn keeps_the_old_helpers_that_launchwrapper_mods_use() {
        let mut files = [
            library("org.apache.logging.log4j:log4j-core:2.0-beta9"),
            library("org.apache.logging.log4j:log4j-api:2.0-beta9"),
        ];
        apply(&mut files, "1.7.10", Some(Loader::Forge));
        for file in files {
            assert!(file.name.ends_with(":2.0-beta9-fixed"));
            let jar = file.downloads.artifact.unwrap();
            assert!(
                jar.url
                    .starts_with("https://files.prismlauncher.org/maven/")
            );
            assert!(jar.url.ends_with(&maven_path(&file.name).unwrap()));
            assert_eq!(jar.sha1.len(), 40);
            assert!(jar.size > 0);
        }
    }

    #[test]
    fn updates_the_library_even_when_a_loader_supplies_its_own_version() {
        for version in [
            "2.0-beta9",
            "2.8.1",
            "2.11.2",
            "2.14.1",
            "2.15.0@jar",
            "2.17.0",
        ] {
            let mut files = [library(&format!(
                "org.apache.logging.log4j:log4j-core:{version}"
            ))];
            apply(&mut files, "1.12.2", None);
            let name = &files[0].name;
            assert_eq!(name, "org.apache.logging.log4j:log4j-core:2.25.6");
            let jar = files[0].downloads.artifact.as_ref().unwrap();
            assert_eq!(jar.path, maven_path(name));
            assert_eq!(jar.sha1, "a79239bdad7a07dc156cba61d4a85969fd98b14d");
        }
    }

    #[test]
    fn leaves_newer_versions_other_groups_and_classifiers_alone() {
        for name in [
            "org.apache.logging.log4j:log4j-api:2.17.1",
            "org.apache.logging.log4j:log4j-core:2.26.0",
            "com.example:log4j-core:2.0-beta9",
            "org.apache.logging.log4j:log4j-core:2.15.0:sources",
            "org.apache.logging.log4j:log4j-core:2.0-beta9-fixed",
            "org.apache.logging.log4j:log4j-core:2.15.0@zip",
            "cpw.mods:modlauncher:8.0.9",
        ] {
            let mut files = [library(name)];
            apply(&mut files, "1.16.5", Some(Loader::Forge));
            assert_eq!(files[0].name, name);
            assert!(files[0].downloads.artifact.is_none());
        }
    }

    #[test]
    fn keeps_modlauncher_on_the_same_major_version_for_forge_1_15() {
        for (game, version) in [
            ("1.15", "5.0.0-milestone.4"),
            ("1.15.1", "5.0.0-milestone.4"),
            ("1.15.2", "5.1.2"),
        ] {
            let name = format!("cpw.mods:modlauncher:{version}");
            let (new, jar) = replacement(&name, game, Some(Loader::Forge)).unwrap();
            assert_eq!(new, "cpw.mods:modlauncher:5.2.0");
            assert_eq!(jar.path, maven_path(&new));
            assert_eq!(
                jar.url,
                format!("{FORGE}/cpw/mods/modlauncher/5.2.0/modlauncher-5.2.0.jar")
            );
            assert_eq!(jar.size, 117_297);
            assert_eq!(jar.sha1, "129fdf838a7b8c123b6cbe7dc088b03756daed9f");
            assert!(replacement(&name, game, None).is_none());
            assert!(replacement(&name, game, Some(Loader::Fabric)).is_none());
            assert!(replacement(&new, game, Some(Loader::Forge)).is_none());
            assert!(replacement(&name, "1.14.4", Some(Loader::Forge)).is_none());
        }
        assert!(replacement("cpw.mods:modlauncher:4.1.0", "1.14.4", Some(Loader::Forge)).is_none());
    }

    #[test]
    fn upgrades_modlauncher_for_newer_java_8_runtimes() {
        for (game, version) in [("1.16.3", "8.0.6"), ("1.16.4", "8.0.9")] {
            let mut files = [library(&format!("cpw.mods:modlauncher:{version}"))];
            apply(&mut files, game, Some(Loader::Forge));
            assert_eq!(files[0].name, "cpw.mods:modlauncher:8.1.3");
        }
    }
}
