use serde::Serialize;

use crate::download::Progress;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallStage {
    Engine,
    Java,
    Installer,
    Libraries,
    Loader,
    Backup,
    Import,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub stage: InstallStage,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub percent: Option<u8>,
}

impl InstallStage {
    pub(super) fn start(self) -> InstallProgress {
        self.progress(Progress::default())
    }

    pub(super) fn progress(self, value: Progress) -> InstallProgress {
        InstallProgress {
            stage: self,
            bytes_done: value.bytes_done,
            bytes_total: value.bytes_total,
            percent: (value.bytes_total > 0 || value.files_total > 0).then(|| value.percent()),
        }
    }

    pub(super) fn bytes(self, done: u64, total: u64) -> InstallProgress {
        self.progress(Progress {
            bytes_done: done,
            bytes_total: total,
            ..Progress::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_total_has_a_percentage() {
        let engine = InstallStage::Engine;
        assert_eq!(engine.start().percent, None);
        let chunk = engine.bytes(2048, 0);
        assert_eq!(chunk.percent, None);
        assert_eq!(chunk.bytes_done, 2048);
        let half = engine.bytes(2048, 4096);
        assert_eq!(
            serde_json::to_value(half).unwrap(),
            serde_json::json!({
                "stage":"engine","bytesDone":2048,"bytesTotal":4096,"percent":50
            })
        );
        let runtime = InstallStage::Java.progress(Progress {
            files_done: 3,
            files_total: 4,
            ..Progress::default()
        });
        assert_eq!(runtime.percent, Some(75));
        assert_eq!(InstallStage::Backup.start().bytes_done, 0);
    }
}
