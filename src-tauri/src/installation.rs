use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use selene_core::download;
use tauri::utils::config::{AppDirectoriesOverride, AppDirectoryOverrides, Config};

const INSTALLED_SERVICE: &str = "io.github.lunixsudo.selene";

pub(crate) static INSTALLATION: LazyLock<Installation> = LazyLock::new(|| {
    let exe = std::env::current_exe().ok();
    Installation::detect(exe.as_deref())
});

pub(crate) struct Installation {
    pub(crate) data_dir: Option<PathBuf>,
    pub(crate) service: String,
}

impl Installation {
    fn detect(exe: Option<&Path>) -> Self {
        let portable = exe
            .and_then(Path::parent)
            .filter(|dir| dir.join("portable.txt").is_file());
        let Some(dir) = portable else {
            return Self {
                data_dir: None,
                service: INSTALLED_SERVICE.to_owned(),
            };
        };

        // Tie each shortcut to its install folder, even if a different copy of Selene is running.
        let location = dir.canonicalize().unwrap_or_else(|_| dir.to_owned());
        let id = download::sha1_bytes(location.as_os_str().as_encoded_bytes());
        Self {
            data_dir: Some(dir.join("data")),
            service: format!("{INSTALLED_SERVICE}.portable.p{id}"),
        }
    }

    pub(crate) fn configure(&self, config: &mut Config) {
        if let Some(data) = &self.data_dir {
            config.identifier.clone_from(&self.service);
            config.app.app_directories_override =
                Some(AppDirectoriesOverride::Directories(AppDirectoryOverrides {
                    local_data: Some(data.join("webview")),
                    ..AppDirectoryOverrides::default()
                }));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn configured(exe: &Path) -> Config {
        let mut config: Config = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let setup = Installation::detect(Some(exe));
        setup.configure(&mut config);
        assert_eq!(config.identifier, setup.service);
        config
    }

    #[test]
    fn installed_copy_keeps_its_identifier_and_storage() {
        let dir = tempfile::tempdir().unwrap();
        let config = configured(&dir.path().join("selene-launcher.exe"));
        assert_eq!(config.identifier, INSTALLED_SERVICE);
        assert!(config.app.app_directories_override.is_none());
    }

    #[test]
    fn portable_storage_and_single_instance_routing_follow_the_folder() {
        let root = tempfile::tempdir().unwrap();
        let mut services = Vec::new();
        for name in ["Сборки", "Playtest"] {
            let folder = root.path().join(name);
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("portable.txt"), []).unwrap();
            let config = configured(&folder.join("selene-launcher.exe"));
            let second = configured(&folder.join("renamed.exe"));
            assert_eq!(config.identifier, second.identifier);
            assert_ne!(config.identifier, INSTALLED_SERVICE);
            assert!(!config.identifier.contains(name));
            let Some(AppDirectoriesOverride::Directories(dirs)) =
                config.app.app_directories_override
            else {
                panic!("expected isolated webview data");
            };
            assert_eq!(dirs.local_data, Some(folder.join("data/webview")));
            assert!(dirs.data.is_none());
            assert!(dirs.config.is_none());
            services.push(config.identifier);
        }
        assert_ne!(services[0], services[1]);
    }
}
