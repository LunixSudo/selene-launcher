use std::borrow::Cow;
use std::io::{self, Read};
use std::path::Path;
use std::sync::LazyLock;

use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use regex::{Regex, RegexBuilder};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

pub fn plugin(data_dir: &Path) -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let file = Target::new(TargetKind::Folder {
        path: data_dir.join("logs"),
        file_name: Some("launcher".into()),
    })
    .format(|out, message, _| {
        let line = message.to_string();
        out.finish(format_args!("{}", redact(&line)));
    });

    tauri_plugin_log::Builder::new()
        .clear_targets()
        .target(file)
        .level(log::LevelFilter::Info)
        .level_for("reqwest", log::LevelFilter::Warn)
        .level_for("hyper_util", log::LevelFilter::Warn)
        .max_file_size(MAX_LOG_BYTES.into())
        .rotation_strategy(RotationStrategy::KeepOne)
        .build()
}

static HOME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let home = std::env::home_dir()?;
    home_pattern(home.to_str()?)
});

// Mods may print a credential in a header, a URL or a list of launch arguments.
static CREDENTIAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
        (?:authorization|(?:set-)?cookie)\s*:
        | \bbearer\s+\S
        | (?:\b|-D)(?:(?:access|refresh|id|client|session|auth|device)[_-]?)?token\b
        | (?:\b|-D)(?:password|passwd|(?:x-)?api[_-]?key|client[_-]?secret|private[_-]?key)\b
        | [?&\#](?:auth|code|sig|signature|key|secret|session)=
        | https?://[^\s/?@]+@
        | \bXBL3\.0\s+
    ",
    )
    .expect("valid credential markers")
});

pub fn report_log(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    let bytes = std::fs::File::open(path)?
        .take(MAX_LOG_BYTES + 1)
        .read_to_string(&mut text)?;
    if bytes == 0 || bytes as u64 > MAX_LOG_BYTES {
        return Err(io::Error::other("unexpected log size"));
    }
    Ok(match redact(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(clean) => clean,
    })
}

fn redact(text: &str) -> Cow<'_, str> {
    let clean = HOME
        .as_ref()
        .map_or(Cow::Borrowed(text), |home| home.replace_all(text, "~"));
    if !CREDENTIAL.is_match(&clean) {
        return clean;
    }
    let mut output = String::with_capacity(clean.len());
    for line in clean.split_inclusive('\n') {
        if CREDENTIAL.is_match(line) {
            output.push_str("[redacted]");
            if line.ends_with('\n') {
                output.push('\n');
            }
        } else {
            output.push_str(line);
        }
    }
    Cow::Owned(output)
}

fn home_pattern(home: &str) -> Option<Regex> {
    const PATH: &AsciiSet = &CONTROLS.add(b' ').add(b'%').add(b'#').add(b'?').add(b'"');
    if home.trim_matches(['/', '\\']).is_empty() {
        return None;
    }
    let (root, path) = home
        .strip_prefix('/')
        .map_or(("", home), |path| ("/", path));
    let pattern = path
        .split(['/', '\\'])
        .map(|part| {
            let encoded = utf8_percent_encode(part, PATH).to_string();
            let plain = regex::escape(part);
            if encoded == part {
                plain
            } else {
                format!("(?:{plain}|{})", regex::escape(&encoded))
            }
        })
        .collect::<Vec<_>>()
        .join(r"[\\/]+");
    RegexBuilder::new(&format!("{root}{pattern}"))
        .case_insensitive(true)
        .build()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hide<'a>(input: &'a str, home: &str) -> Cow<'a, str> {
        home_pattern(home).unwrap().replace_all(input, "~")
    }

    #[test]
    fn hides_the_home_folder_in_any_form() {
        let log = "C:\\Users\\Ivan\\x | file:/C:/Users/Ivan/y | c:\\users\\ivan\\z | Ivan";
        assert_eq!(
            hide(log, "C:\\Users\\Ivan"),
            "~\\x | file:/~/y | ~\\z | Ivan"
        );
        assert_eq!(
            hide("file:///home/Max%20G/log", "/home/Max G"),
            "file://~/log"
        );
        assert_eq!(hide("/home/A.B /home/AxB", "/home/A.B"), "~ /home/AxB");
        assert!(home_pattern("/").is_none());
    }

    #[test]
    fn a_home_path_can_use_unicode_case_and_escaped_separators() {
        let input = r"C:\\Users\\АННА И\\game | c:/users/Анна И/logs | C:/Users\анна и/mods";
        assert_eq!(
            hide(input, r"C:\Users\Анна И"),
            r"~\\game | ~/logs | ~/mods"
        );
        assert_eq!(
            hide("file:///C:/Users/%D0%AF%20X/log", r"C:\Users\Я X"),
            "file:///~/log"
        );
    }

    #[test]
    fn only_drops_lines_with_credential_markers() {
        for line in [
            "Authorization: Basic dummy",
            "--accessToken dummy",
            r#"{"refresh_token":"dummy"}"#,
            "Cookie: options=dummy",
            "X-Api-Key: dummy",
            "https://service.test/path?a=1&sig=dummy",
            "https://guest:dummy@service.test/path",
            "some java -Dpassword=dummy",
        ] {
            let input = format!("before\n{line}\nafter");
            assert_eq!(redact(&input), "before\n[redacted]\nafter");
        }
        let input = "Java 21.0.2\nDownloaded https://service.test/files/1";
        assert!(matches!(redact(input), Cow::Borrowed(_)));
    }
}
