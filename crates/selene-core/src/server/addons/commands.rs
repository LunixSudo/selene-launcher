use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::Path;

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Engine;
use crate::archive;
use crate::fs::{is_link, read_limited};

const MAX_MANIFEST: u64 = 128 * 1024;
const MAX_COMMANDS: usize = 2048;

#[derive(Debug, Serialize)]
pub struct DeclaredCommand {
    name: String,
    plugin: Option<String>,
    aliases: Vec<String>,
    usage: Vec<String>,
}

#[derive(Deserialize)]
struct Descriptor {
    name: String,
    commands: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct CommandsFile {
    #[expect(
        clippy::zero_sized_map_values,
        reason = "The YAML mapping's keys are public command names. Discard the expansions."
    )]
    aliases: BTreeMap<String, IgnoredAny>,
}

pub fn declared_commands(dir: &Path, engine: Engine) -> Vec<DeclaredCommand> {
    if !engine.plugins() {
        return Vec::new();
    }
    let mut commands = server_aliases(&dir.join("commands.yml"));
    let plugins = dir.join("plugins");
    if !plugins
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !is_link(&m))
    {
        return commands;
    }
    let Ok(files) = fs::read_dir(plugins) else {
        return commands;
    };
    let mut jars: Vec<_> = files
        .take(4096)
        .flatten()
        .filter(|file| file.file_name().to_str().is_some_and(super::jar_name))
        .map(|file| file.path())
        .collect();
    jars.sort_unstable();
    for path in jars.iter().take(512) {
        if commands.len() >= MAX_COMMANDS {
            break;
        }
        let Some(plugin) = descriptor(path) else {
            continue;
        };
        let available = MAX_COMMANDS - commands.len();
        for (command, fields) in plugin.commands.into_iter().take(available) {
            let Some(name) = command_name(&command) else {
                continue;
            };
            let aliases = aliases(fields.get("aliases"), &name);
            let usage = usages(fields.get("usage").and_then(Value::as_str), &name);
            commands.push(DeclaredCommand {
                name,
                plugin: Some(plugin.name.clone()),
                aliases,
                usage,
            });
        }
    }
    commands
}

fn regular(path: &Path, max: u64) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && !is_link(&m) && m.len() <= max)
}

fn parse<T: DeserializeOwned>(input: &[u8]) -> Option<T> {
    let options = serde_saphyr::options! {
        budget: serde_saphyr::budget! {
            max_documents: 1,
            max_inclusion_depth: 0,
            max_aliases: 0,
            max_anchors: 0,
            max_merge_keys: 0,
            max_depth: 24,
            max_nodes: 32_768,
            max_events: 65_536,
            max_total_scalar_bytes: 131_072,
        },
    };
    serde_saphyr::from_slice_with_options(input, options).ok()
}

// An explicit install must also notice a renamed or disabled copy. If the
// identity cannot be checked, leave the owner's plugins alone.
pub(in crate::server) fn plugin_matches(path: &Path, name: &str, class: &str) -> Option<bool> {
    #[derive(Deserialize)]
    struct Identity {
        name: String,
    }

    if !regular(path, 256 * 1024 * 1024) {
        return None;
    }
    let mut jar = archive::open(path).ok()?;
    if jar.by_name(class).is_ok() {
        return Some(true);
    }
    for file in ["plugin.yml", "paper-plugin.yml"] {
        let manifest = match jar.by_name(file) {
            Ok(manifest) => manifest,
            Err(zip::result::ZipError::FileNotFound) => continue,
            Err(_) => return None,
        };
        if !manifest.is_file() || manifest.is_symlink() || manifest.size() > MAX_MANIFEST {
            return None;
        }
        let identity: Identity = parse(&read_limited(manifest, MAX_MANIFEST).ok()?)?;
        if identity.name.eq_ignore_ascii_case(name) {
            return Some(true);
        }
    }
    Some(false)
}

fn descriptor(path: &Path) -> Option<Descriptor> {
    if !regular(path, 256 * 1024 * 1024) {
        return None;
    }
    let mut jar = archive::open(path).ok()?;
    let manifest = jar.by_name("plugin.yml").ok()?;
    if !manifest.is_file() || manifest.is_symlink() || manifest.size() > MAX_MANIFEST {
        return None;
    }
    let bytes = read_limited(manifest, MAX_MANIFEST).ok()?;
    let plugin: Descriptor = parse(&bytes)?;
    command_name(&plugin.name).map(|_| plugin)
}

fn server_aliases(path: &Path) -> Vec<DeclaredCommand> {
    if !regular(path, MAX_MANIFEST) {
        return Vec::new();
    }
    let file = File::open(path)
        .and_then(|file| read_limited(file, MAX_MANIFEST))
        .ok()
        .and_then(|bytes| parse::<CommandsFile>(&bytes));
    let Some(file) = file else { return Vec::new() };
    file.aliases
        .into_keys()
        .filter_map(|s| command_name(&s))
        .take(MAX_COMMANDS)
        .map(|name| DeclaredCommand {
            name,
            plugin: None,
            aliases: Vec::new(),
            usage: Vec::new(),
        })
        .collect()
}

fn command_name(value: &str) -> Option<String> {
    (!value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')))
    .then(|| value.to_ascii_lowercase())
}

fn aliases(value: Option<&Value>, name: &str) -> Vec<String> {
    let Some(value) = value else {
        return Vec::new();
    };
    let values = value
        .as_array()
        .map_or_else(|| std::slice::from_ref(value), Vec::as_slice);
    let mut aliases = Vec::new();
    for alias in values
        .iter()
        .filter_map(Value::as_str)
        .filter_map(command_name)
    {
        if alias != name && !aliases.contains(&alias) {
            aliases.push(alias);
            if aliases.len() >= 16 {
                break;
            }
        }
    }
    aliases
}

fn usages(text: Option<&str>, name: &str) -> Vec<String> {
    text.unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (command, args) = line
                .trim()
                .trim_start_matches('/')
                .split_once(char::is_whitespace)?;
            let args = args.split_once(" - ").map_or(args, |(args, _)| args).trim();
            ((command.eq_ignore_ascii_case(name) || command == "<command>")
                && !args.is_empty()
                && args.len() <= 160
                && args
                    .chars()
                    .all(|c| c.is_alphanumeric() || " <>[]|/:.,+-_{}()?*=".contains(c)))
            .then(|| args.to_owned())
        })
        .take(8)
        .collect()
}

#[cfg(test)]
mod tests;
