use std::io::Write;

use zip::{ZipWriter, write::SimpleFileOptions};

use super::*;

fn jar(path: &Path, manifest: &str) {
    let mut jar = ZipWriter::new(File::create(path).unwrap());
    jar.start_file("plugin.yml", SimpleFileOptions::default())
        .unwrap();
    jar.write_all(manifest.as_bytes()).unwrap();
    jar.finish().unwrap();
}

#[test]
fn lists_plugin_commands_without_loading_classes_or_expanding_server_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let plugins = dir.path().join("plugins");
    fs::create_dir(&plugins).unwrap();
    jar(
        &plugins.join("homes.jar"),
        r"
name: Homes
main: example.Home
version: 1.0
commands:
  home:
    aliases: [h, GoHome]
    permission: homes.home
    usage: /<command> [player]
  warp:
    aliases: w
    usage: |
      /warp set <name>
      /warp remove <name>
  spawn:
",
    );
    fs::write(
        dir.path().join("commands.yml"),
        "aliases:\n  lobby:\n  - warp private_spawn\n",
    )
    .unwrap();
    let list = declared_commands(dir.path(), Engine::Paper);
    assert_eq!(list.len(), 4);
    let home = list.iter().find(|c| c.name == "home").unwrap();
    assert_eq!(home.plugin.as_deref(), Some("Homes"));
    assert_eq!(home.aliases, ["h", "gohome"]);
    assert_eq!(home.usage, ["[player]"]);
    let warp = list.iter().find(|c| c.name == "warp").unwrap();
    assert_eq!(warp.aliases, ["w"]);
    assert_eq!(warp.usage, ["set <name>", "remove <name>"]);
    assert!(
        !serde_json::to_string(&list)
            .unwrap()
            .contains("private_spawn")
    );
    assert!(declared_commands(dir.path(), Engine::Fabric).is_empty());
}

#[test]
fn broken_disabled_or_excessive_descriptors_do_not_remove_the_other_suggestions() {
    let dir = tempfile::tempdir().unwrap();
    let plugins = dir.path().join("plugins");
    fs::create_dir(&plugins).unwrap();
    fs::write(plugins.join("broken.jar"), b"oops").unwrap();
    jar(
        &plugins.join("off.jar.disabled"),
        "name: Off\ncommands:\n  off: {}",
    );
    jar(&plugins.join("wrong.jar"), "name: Wrong\ncommands: [");
    jar(
        &plugins.join("big.jar"),
        &format!(
            "name: Big\ncommands:\n  load: {{}}\n#{}",
            "b".repeat(150_000)
        ),
    );
    jar(
        &plugins.join("good.jar"),
        r#"
name: Good
commands:
  "two words": {}
  helpme:
    aliases: [" ", assistant, assistant, "with space"]
    usage: |
      /other command
      /helpme list
      /helpme <enable/disable> [player] - Toggle tips
"#,
    );
    let list = declared_commands(dir.path(), Engine::Purpur);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].aliases, ["assistant"]);
    assert_eq!(list[0].usage, ["list", "<enable/disable> [player]"]);
}

#[test]
fn reading_suggestions_does_not_create_directories() {
    let dir = tempfile::tempdir().unwrap();
    assert!(declared_commands(dir.path(), Engine::Paper).is_empty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
