//! Reads the last effective level-name with the same line and escape rules as java.util.Properties.

use std::borrow::Cow;

use super::{Result, invalid};

const SPACE: [char; 3] = [' ', '\t', '\x0c'];

pub(super) fn level_name(text: &str) -> Result<String> {
    let mut name = "world".to_owned();
    let mut pending = String::new();
    for line in text.replace("\r\n", "\n").split(['\n', '\r']) {
        let line = line.trim_start_matches(SPACE);
        if pending.is_empty() && (line.is_empty() || line.starts_with(['#', '!'])) {
            continue;
        }
        let slashes = line.bytes().rev().take_while(|&b| b == b'\\').count();
        if slashes % 2 == 1 {
            pending.push_str(&line[..line.len() - 1]);
            continue;
        }
        pending.push_str(line);
        read_setting(&pending, &mut name)?;
        pending.clear();
    }
    if !pending.is_empty() {
        read_setting(&pending, &mut name)?;
    }
    Ok(name)
}

fn read_setting(line: &str, name: &mut String) -> Result<()> {
    let mut chars = line.char_indices();
    let mut end = line.len();
    while let Some((i, ch)) = chars.next() {
        if ch == '\\' {
            chars.next();
        } else if matches!(ch, '=' | ':') || SPACE.contains(&ch) {
            end = i;
            break;
        }
    }
    if unescape(&line[..end])? == "level-name" {
        let value = line[end..].trim_start_matches(SPACE);
        let value = value.strip_prefix(['=', ':']).unwrap_or(value);
        *name = unescape(value.trim_start_matches(SPACE))?.into_owned();
    }
    Ok(())
}

fn unescape(raw: &str) -> Result<Cow<'_, str>> {
    if !raw.contains('\\') {
        return Ok(Cow::Borrowed(raw));
    }
    let malformed = || invalid("invalidPath");
    let mut output = Vec::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(mut ch) = chars.next() {
        if ch == '\\' {
            ch = match chars.next().ok_or_else(malformed)? {
                'u' => {
                    let mut code = 0u16;
                    for _ in 0..4 {
                        let digit = chars
                            .next()
                            .and_then(|c| c.to_digit(16))
                            .and_then(|n| u16::try_from(n).ok())
                            .ok_or_else(malformed)?;
                        code = (code << 4) | digit;
                    }
                    output.push(code);
                    continue;
                }
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                'f' => '\x0c',
                other => other,
            };
        }
        output.extend_from_slice(ch.encode_utf16(&mut [0; 2]));
    }
    String::from_utf16(&output)
        .map(Cow::Owned)
        .map_err(|_| malformed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_follow_java_separators_comments_and_duplicate_keys() {
        for (settings, expected) in [
            ("# level-name=skip\n! level-name=skip", "world"),
            ("level-name=first\rlevel-name \t : second", "second"),
            ("! ignore\\\n level-name=Spawn", "Spawn"),
            ("level-name=One\\\r\n \tTwo\\\n  Three", "OneTwoThree"),
            ("level-\\u006eame=A\\:B\\=C", "A:B=C"),
            ("level-name=original\nlevel-name\\ =decoy", "original"),
            ("motd=literal\\\\\nlevel-name Real", "Real"),
            ("motd=hello\\\r\n level-name=decoy", "world"),
            ("level-name=Actual \n", "Actual "),
            ("level-name", ""),
        ] {
            assert_eq!(level_name(settings).unwrap(), expected, "{settings:?}");
        }
        for settings in [
            "level-name=\\u000",
            "level-name=\\uD83C",
            "level-\\uXYZ1=bad",
        ] {
            assert!(level_name(settings).is_err());
        }
    }
}
