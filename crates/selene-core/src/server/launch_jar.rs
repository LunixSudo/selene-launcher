use std::collections::HashSet;
use std::io::{Cursor, Write};
use std::path::Path;

use reqwest::Client;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{InstallProgress, InstallStage, invalid};
use crate::download::{self, Check, Download};
use crate::loader::{self, Loader, MavenLibrary};
use crate::{Error, Result, fs};

pub(super) struct Launcher {
    pub loader: Loader,
    pub main_class: &'static str,
    pub properties: Option<(&'static str, &'static str)>,
}

impl Launcher {
    pub(super) fn class_path(
        &self,
        libraries: &[MavenLibrary],
        game: &str,
        build: &str,
    ) -> Result<Vec<String>> {
        if libraries.len() > 128 || !loader::matches_versions(libraries, game, self.loader, build) {
            return Err(invalid("invalidDownload"));
        }
        let mut seen = HashSet::new();
        libraries
            .iter()
            .map(|lib| {
                let repo = lib.url.trim_end_matches('/');
                let allowed = repo == "https://maven.fabricmc.net"
                    || (self.loader == Loader::Quilt
                        && repo == "https://maven.quiltmc.org/repository/release");
                if !allowed
                    || !lib
                        .name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-+_:".contains(&b))
                {
                    return Err(invalid("invalidDownload"));
                }
                let path =
                    loader::maven_path(&lib.name).ok_or_else(|| invalid("invalidDownload"))?;
                if !seen.insert(path.to_ascii_lowercase()) {
                    return Err(invalid("invalidDownload"));
                }
                Ok(path)
            })
            .collect()
    }

    pub(super) async fn install(
        &self,
        client: &Client,
        dir: &Path,
        entry: &str,
        libraries: Vec<MavenLibrary>,
        paths: &[String],
        report: &(impl Fn(InstallProgress) + Sync),
    ) -> Result<()> {
        let files = libraries
            .into_iter()
            .zip(paths)
            .map(|(lib, path)| {
                let sha1 = lib
                    .sha1
                    .filter(|digest| {
                        digest.len() == 40 && digest.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                    .ok_or_else(|| invalid("noChecksum"))?;
                Ok(Download {
                    url: format!("{}/{path}", lib.url.trim_end_matches('/')),
                    path: dir.join("libraries").join(path),
                    size: lib.size.unwrap_or_default(),
                    sha1,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        download::install_files(client, files, 6, Check::Hash, |progress| {
            report(InstallStage::Libraries.progress(progress));
        })
        .await?;
        report(InstallStage::Loader.start());
        let destination = dir.join(entry);
        let jar = self
            .jar(paths)
            .map_err(|error| Error::io(&destination, error))?;
        fs::write_atomic(&destination, &jar).await
    }

    pub(super) fn jar(&self, paths: &[String]) -> std::io::Result<Vec<u8>> {
        let mut jar = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        jar.start_file("META-INF/MANIFEST.MF", options)?;
        write!(
            jar,
            "Manifest-Version: 1.0\r\nMain-Class: {}\r\n",
            self.main_class
        )?;
        // The JAR manifest folds long header lines with a leading space.
        let class_path = format!("Class-Path: libraries/{}", paths.join(" libraries/"));
        for (index, line) in class_path.as_bytes().chunks(69).enumerate() {
            if index != 0 {
                jar.write_all(b" ")?;
            }
            jar.write_all(line)?;
            jar.write_all(b"\r\n")?;
        }
        jar.write_all(b"\r\n")?;
        if let Some((file, contents)) = self.properties {
            jar.start_file(file, options)?;
            jar.write_all(contents.as_bytes())?;
        }
        Ok(jar.finish()?.into_inner())
    }
}
