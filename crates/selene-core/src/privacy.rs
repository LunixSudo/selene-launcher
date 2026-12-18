use std::io::ErrorKind;
use std::path::Path;

use serde::Serialize;

use crate::{Error, Result, fs};

const ACCEPTED_FILE: &str = "privacy-accepted.txt";

#[derive(Debug, Serialize)]
pub struct PrivacyStatus {
    pub version: &'static str,
    pub accepted: bool,
    pub updated: bool,
}

pub async fn status(dir: &Path, version: &'static str) -> Result<PrivacyStatus> {
    let path = dir.join(ACCEPTED_FILE);
    let previous = match tokio::fs::read_to_string(&path).await {
        Ok(value) => Some(value),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(Error::io(path, error)),
    };
    let accepted = previous
        .as_deref()
        .is_some_and(|value| value.trim() == version);
    Ok(PrivacyStatus {
        version,
        accepted,
        updated: previous.is_some() && !accepted,
    })
}

pub async fn accept(dir: &Path, version: &str) -> Result<()> {
    fs::write_atomic(&dir.join(ACCEPTED_FILE), version.as_bytes()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_current_version_is_accepted()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("data");
        let initial = status(&dir, "v1").await?;
        assert!(!initial.accepted && !initial.updated);
        assert!(!dir.exists());

        accept(&dir, "v1").await?;
        assert!(status(&dir, "v1").await?.accepted);
        let changed = status(&dir, "v2").await?;
        assert!(!changed.accepted && changed.updated);
        accept(&dir, "v2").await?;
        let current = status(&dir, "v2").await?;
        assert!(current.accepted && !current.updated);
        Ok(())
    }

    #[tokio::test]
    async fn storage_errors_are_not_a_first_run()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        tokio::fs::create_dir(dir.join(ACCEPTED_FILE)).await?;
        assert!(matches!(status(dir, "v1").await, Err(Error::Io { .. })));
        assert!(matches!(accept(dir, "v1").await, Err(Error::Io { .. })));
        assert!(dir.join(ACCEPTED_FILE).is_dir());
        Ok(())
    }
}
