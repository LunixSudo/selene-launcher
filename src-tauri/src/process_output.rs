use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

const FLUSH_INTERVAL: Duration = Duration::from_millis(100);
const DRAIN_LIMIT: Duration = Duration::from_secs(3);
const MAX_LINE_BYTES: u64 = 64 * 1024;
const LOG_BYTES: usize = 2 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct LogBuffer<const LIMIT: usize> {
    lines: VecDeque<String>,
    bytes: usize,
    end: u64,
}

#[derive(Default, serde::Serialize)]
pub struct LogSnapshot {
    pub first: u64,
    pub lines: Vec<String>,
    pub end: u64,
}

impl<const LIMIT: usize> LogBuffer<LIMIT> {
    pub(crate) fn end(&self) -> u64 {
        self.end
    }

    pub(crate) fn push(&mut self, line: String) {
        let line = if line.len() > LOG_BYTES {
            "…".into()
        } else {
            line
        };
        self.bytes += line.len();
        self.lines.push_back(line);
        self.end += 1;
        while self.lines.len() > LIMIT || self.bytes > LOG_BYTES {
            let Some(first) = self.lines.pop_front() else {
                break;
            };
            self.bytes -= first.len();
        }
    }

    pub(crate) fn tail_contains(&self, text: &str, count: usize) -> bool {
        self.lines
            .iter()
            .rev()
            .take(count)
            .any(|line| line.contains(text))
    }

    pub(crate) fn clear(&mut self) {
        self.lines.clear();
        self.bytes = 0;
        // Leave a gap between runs even if the new process hasn't printed anything yet.
        self.end += 1;
    }

    pub(crate) fn snapshot(&self, after: u64) -> LogSnapshot {
        let first = self.end - self.lines.len() as u64;
        let offset = usize::try_from(after.saturating_sub(first)).unwrap_or(usize::MAX);
        LogSnapshot {
            first,
            lines: self.lines.iter().skip(offset).cloned().collect(),
            end: self.end,
        }
    }
}

/// Both pipes send the same notification. Read the latest lines in order only while the console is
/// open.
pub(crate) async fn capture<T>(
    wait: impl Future<Output = T>,
    stdout: Option<impl AsyncRead + Unpin>,
    stderr: Option<impl AsyncRead + Unpin>,
    token: &str,
    append: impl Fn(String),
    mut changed: impl FnMut(),
) -> T {
    let pending = Notify::new();
    let push = |line| {
        append(line);
        pending.notify_one();
    };
    let mut output = pin!(async {
        tokio::join!(read(stdout, token, &push), read(stderr, token, &push));
    });
    let mut wait = pin!(wait);
    let mut status = pin!(async {
        tokio::select! {
            result = &mut wait => {
                // A child can inherit the pipes and keep them open after its parent exits.
                let _ = timeout(DRAIN_LIMIT, &mut output).await;
                result
            }
            () = &mut output => wait.await,
        }
    });
    loop {
        tokio::select! {
            result = &mut status => {
                changed();
                return result;
            }
            () = async {
                pending.notified().await;
                sleep(FLUSH_INTERVAL).await;
            } => changed(),
        }
    }
}

async fn read(input: Option<impl AsyncRead + Unpin>, token: &str, append: impl Fn(String)) {
    let Some(input) = input else { return };
    let mut reader = BufReader::new(input);
    let mut bytes = Vec::new();
    let mut oversized = false;
    loop {
        bytes.clear();
        let count = (&mut reader)
            .take(MAX_LINE_BYTES + 1)
            .read_until(b'\n', &mut bytes)
            .await;
        let Ok(count) = count else { return };
        if count == 0 {
            if oversized {
                append("…".to_owned());
            }
            return;
        }
        oversized |= count as u64 > MAX_LINE_BYTES;
        if oversized {
            if bytes.ends_with(b"\n") {
                append("…".to_owned());
                oversized = false;
            }
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_end_matches(['\r', '\n']);
        // Offline sessions can use "0" as a placeholder.
        let line = if token.len() >= 8 {
            text.replace(token, "<hidden>")
        } else {
            text.to_owned()
        };
        append(line);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use tokio::io::{AsyncWriteExt, duplex, empty};

    use super::*;

    #[tokio::test]
    async fn consumes_both_pipes_and_redacts_complete_tokens() {
        let out = b"startup\r\n0\ntest-fixture\n";
        let err = b"error: test-fixture\nfinal line";
        let messages = RefCell::new(Vec::new());
        let published = Cell::new(0);
        let code = capture(
            async { 7 },
            Some(out.as_slice()),
            Some(err.as_slice()),
            "test-fixture",
            |line| messages.borrow_mut().push(line),
            || published.set(messages.borrow().len()),
        )
        .await;
        assert_eq!(code, 7);
        let mut lines = messages.into_inner();
        lines.sort();
        assert_eq!(
            lines,
            ["0", "<hidden>", "error: <hidden>", "final line", "startup"]
        );
        assert_eq!(published.get(), 5);
    }

    #[tokio::test]
    async fn skips_oversized_lines_without_disclosing_token_fragments() {
        let mut stream = vec![b'x'; 65_532];
        stream.extend_from_slice(b"test-fixture\nok\ninvalid-\xff\n");
        stream.extend(std::iter::repeat_n(b'y', 200_000));
        let messages = RefCell::new(Vec::new());
        read(Some(stream.as_slice()), "test-fixture", |line| {
            messages.borrow_mut().push(line);
        })
        .await;
        assert_eq!(messages.into_inner(), ["…", "ok", "invalid-�", "…"]);
    }

    #[tokio::test(start_paused = true)]
    async fn inherited_pipes_close_after_one_drain_deadline() {
        let (mut child, out) = duplex(64);
        child.write_all(b"0\nstop\n").await.unwrap();
        let started = tokio::time::Instant::now();
        let messages = RefCell::new(Vec::new());
        capture(
            async {},
            Some(out),
            Some(empty()),
            "0",
            |line| messages.borrow_mut().push(line),
            || {},
        )
        .await;
        assert_eq!(messages.into_inner(), ["0", "stop"]);
        assert!(started.elapsed() <= DRAIN_LIMIT + Duration::from_millis(5));
        assert!(child.write_all(b"late\n").await.is_err());
    }
}
