use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde::Serialize;

pub(super) type Forms = BTreeMap<String, BTreeSet<Form>>;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(untagged)]
pub(super) enum Form {
    Brigadier(String),
    Plugin { usage: String },
    Redirect { redirect: String },
}

impl Form {
    fn len(&self) -> usize {
        match self {
            Self::Brigadier(value)
            | Self::Plugin { usage: value }
            | Self::Redirect { redirect: value } => value.len(),
        }
    }
}

const MAX_NAMES: usize = 512;
const MAX_FORMS: usize = 64;
const MAX_BYTES: usize = 64 * 1024;

#[derive(Default)]
pub(super) struct ConsoleHelp {
    query: Option<Query>,
    forms: Forms,
    bytes: usize,
}

struct Query {
    name: Option<String>,
    plugin: bool,
    deadline: Instant,
    remaining: u16,
}

impl Query {
    fn parse(command: &str) -> Option<Self> {
        let mut words = command.split_ascii_whitespace();
        let first = words.next()?;
        let plugin = !matches!(first, "help" | "minecraft:help" | "bukkit:help" | "?");
        let name = match (plugin, words.next()) {
            (true, Some("help")) if valid_name(first) => Some(first.to_owned()),
            (false, None) => None,
            (false, Some(page)) if page.parse::<u16>().is_ok() => None,
            (false, Some(word)) if valid_name(word) => Some(word.to_owned()),
            _ => return None,
        };
        // Detailed help can repeat values typed by the user. Only learn a command's own usage.
        if words.next().is_some() {
            return None;
        }
        Some(Self {
            name,
            plugin,
            deadline: Instant::now() + Duration::from_secs(3),
            remaining: 1024,
        })
    }

    fn accepts(&self, name: &str, forms: &Forms) -> bool {
        let Some(wanted) = &self.name else {
            return true;
        };
        let target = |key: &str| {
            forms.get(key)?.iter().find_map(|form| match form {
                Form::Redirect { redirect } => Some(redirect),
                _ => None,
            })
        };
        wanted.eq_ignore_ascii_case(name)
            || target(name).is_some_and(|alias| alias.eq_ignore_ascii_case(wanted))
            || target(wanted).is_some_and(|alias| alias.eq_ignore_ascii_case(name))
    }
}

impl ConsoleHelp {
    pub(super) fn request(&mut self, command: &str) {
        self.query = Query::parse(command);
    }

    pub(super) fn cancel(&mut self) {
        self.query = None;
    }

    pub(super) fn snapshot(&self) -> Forms {
        self.forms.clone()
    }

    pub(super) fn observe(&mut self, line: &str) -> bool {
        let Some(query) = self.query.as_mut() else {
            return false;
        };
        if query.remaining == 0 || Instant::now() >= query.deadline || self.bytes >= MAX_BYTES {
            self.query = None;
            return false;
        }
        query.remaining -= 1;
        let Some((name, form)) = parse_usage(line, query, &self.forms) else {
            return false;
        };
        let cost = name.len() + form.len();
        if self.bytes + cost > MAX_BYTES {
            return false;
        }
        if let Some(known) = self.forms.get_mut(name) {
            if form.len() == 0 || known.len() >= MAX_FORMS || !known.insert(form) {
                return false;
            }
        } else {
            if self.forms.len() >= MAX_NAMES {
                return false;
            }
            let mut variants = BTreeSet::new();
            if form.len() > 0 {
                variants.insert(form);
            }
            self.forms.insert(name.to_owned(), variants);
        }
        self.bytes += cost;
        true
    }
}

fn valid_name(name: &str) -> bool {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:[a-zA-Z0-9_][a-zA-Z0-9_.-]*:)?/?[a-zA-Z0-9_][a-zA-Z0-9_.-]*$")
            .expect("valid command name")
    });
    name.len() <= 96 && NAME.is_match(name)
}

fn parse_usage<'a>(line: &'a str, query: &Query, forms: &Forms) -> Option<(&'a str, Form)> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?:\[[0-9:.]+\] )?",
            r"(?:\[Server thread/INFO\](?: \[minecraft/MinecraftServer\])?|\[[0-9:.]+ INFO\]): ",
        ))
        .expect("valid server help header")
    });
    if line.len() > 1024 || line.chars().any(char::is_control) {
        return None;
    }
    let message = line.get(HEADER.find(line)?.end()..)?.trim_end();
    let (text, plugin) = if let Some(text) = message.strip_prefix("Usage: /") {
        (text, true)
    } else if query.plugin {
        (message.strip_prefix("> /")?, true)
    } else {
        (message.strip_prefix('/')?, false)
    };
    let (word, args) = text.split_once(' ').unwrap_or((text, ""));
    let name = word.strip_suffix(':').unwrap_or(word);
    if !valid_name(name) {
        return None;
    }
    if word.ends_with(':') && !plugin {
        return Some((
            name,
            match args.strip_prefix("Alias for /") {
                Some(target) if valid_name(target) => Form::Redirect {
                    redirect: target.to_owned(),
                },
                _ => Form::Brigadier(String::new()),
            },
        ));
    }
    if !query.accepts(name, forms) || word.ends_with(':') {
        return None;
    }
    if let Some(target) = args.strip_prefix("-> ") {
        return valid_name(target).then(|| {
            (
                name,
                Form::Redirect {
                    redirect: target.to_owned(),
                },
            )
        });
    }
    if args.len() > 384
        || !args
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" _-./:<>[]()|".contains(&c))
    {
        return None;
    }
    let form = if plugin {
        Form::Plugin {
            usage: args.to_owned(),
        }
    } else {
        Form::Brigadier(args.to_owned())
    };
    Some((name, form))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_expired_and_flooded_queries_do_not_capture_late_lines() {
        let mut help = ConsoleHelp::default();
        let line = "[Server thread/INFO]: /late <player>";
        help.request("?");
        help.cancel();
        assert!(!help.observe(line));

        help.request("help");
        help.query.as_mut().unwrap().deadline = Instant::now();
        assert!(!help.observe(line));

        help.request("help 2");
        for _ in 0..1024 {
            assert!(!help.observe("[Server thread/INFO]: message"));
        }
        assert!(!help.observe(line));
        assert!(help.snapshot().is_empty());
        help.request("help late");
        assert!(help.observe(line));
    }

    #[test]
    fn usage_limits_apply_to_the_whole_session_and_allow_more_detail_for_known_names() {
        let mut help = ConsoleHelp::default();
        help.request("help");
        for id in 0..MAX_NAMES {
            assert!(help.observe(&format!("[15:42:53 INFO]: /cmd{id}")));
        }
        help.request("help 2");
        assert!(!help.observe("[15:42:54 INFO]: /excess"));
        for id in 0..MAX_FORMS {
            let line = format!("[15:42:55 INFO]: /cmd1 mode{id}");
            assert!(help.observe(&line));
            let bytes = help.bytes;
            assert!(!help.observe(&line));
            assert_eq!(help.bytes, bytes);
        }
        assert!(!help.observe("[15:42:56 INFO]: /cmd1 other"));
        let names = help.snapshot();
        assert_eq!(names.len(), MAX_NAMES);
        assert_eq!(names["cmd1"].len(), MAX_FORMS);
    }

    #[test]
    fn long_usages_stop_at_the_byte_budget() {
        let mut help = ConsoleHelp::default();
        help.request("help");
        let arg = "a".repeat(252);
        for id in 0..MAX_BYTES / 256 {
            assert!(help.observe(&format!("[Server thread/INFO]: /c{id:03} {arg}")));
        }
        assert_eq!(help.bytes, MAX_BYTES);
        help.request("help");
        assert!(!help.observe("[Server thread/INFO]: /other"));
    }
}
