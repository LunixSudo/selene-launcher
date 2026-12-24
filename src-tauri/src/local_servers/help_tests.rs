use super::Session;
use super::command_help::Form;

#[test]
fn command_help_reads_brigadier_replies_and_merges_more_specific_forms_once() {
    let mut session = Session::default();
    let preamble = "[18:56:40] [Server thread/INFO]: ";
    session.append(format!("{preamble}/before <ignored>"));
    assert!(session.snapshot(0).command_help.is_none());
    session.help.request("help");
    for usage in [
        "/skybase (create|invite|list|badge)",
        "/sb -> skybase",
        "/cloud:moon mode <gamemode>",
        "//sculpt sphere <block>",
    ] {
        session.append(format!("{preamble}{usage}"));
    }
    let snapshot = session.snapshot(0);
    let known = snapshot.command_help.unwrap();
    assert_eq!(known.len(), 4);
    assert!(known["/sculpt"].contains(&Form::Brigadier("sphere <block>".into())));
    assert!(known["sb"].contains(&Form::Redirect {
        redirect: "skybase".into()
    }));
    let end = snapshot.output.end;
    session.help.request("help skybase");
    for _ in 0..2 {
        session.append(format!("{preamble}/skybase invite <player>"));
    }
    session.append(format!("{preamble}/different <not_a_match>"));
    let next = session.snapshot(end);
    let more = next.command_help.unwrap();
    assert_eq!(more.len(), 4);
    assert_eq!(more["skybase"].len(), 2);
    assert!(more["skybase"].contains(&Form::Brigadier("invite <player>".into())));
    assert!(session.snapshot(next.output.end).command_help.is_none());
    session.reset_console();
    assert!(
        session
            .snapshot(next.output.end)
            .command_help
            .unwrap()
            .is_empty()
    );
}

#[test]
fn command_help_handles_bukkit_topics_and_forge_without_copying_descriptions() {
    let mut session = Session::default();
    session.help.request("help aliases");
    for line in [
        "[19:00:00 INFO]: /luckperms: Manage permissions",
        "[19:00:00 INFO]: /lp: Alias for /luckperms",
        "[19:00:00 INFO]: /server: Added by a plugin",
    ] {
        session.append(line.to_owned());
    }
    session.help.request("help server");
    session.append("[19:00:01 INFO]: Usage: /server (join|status)".to_owned());
    session.help.request("minecraft:help");
    session.append(
        "[17:30:18] [Server thread/INFO] [minecraft/MinecraftServer]: /homes <player>".to_owned(),
    );
    let help = session.snapshot(0).command_help.unwrap();
    assert_eq!(help.len(), 4);
    assert!(help["lp"].contains(&Form::Redirect {
        redirect: "luckperms".into()
    }));
    assert!(help["luckperms"].is_empty());
    assert!(help["server"].contains(&Form::Plugin {
        usage: "(join|status)".into()
    }));
    assert!(help["homes"].contains(&Form::Brigadier("<player>".into())));
}

#[test]
fn plugin_help_only_captures_the_requested_plugins_examples_including_its_alias() {
    let mut session = Session::default();
    session.help.request("help aliases");
    session.append("[19:00:00 INFO]: /lp: Alias for /luckperms".to_owned());
    session.help.request("luckperms help");
    for line in [
        "[19:00:01 INFO]: > /lp user <user>",
        "[19:00:01 INFO]: > /lp verbose <on|record|off|upload> [filter]",
        "[19:00:01 INFO]: > /other user <user>",
        "[19:00:01 INFO]: > /other: An unrelated topic",
        "[19:00:01 INFO]: <Player> > /lp chat",
    ] {
        session.append(line.to_owned());
    }
    session.help.request("lp help");
    for id in 0..22 {
        session.append(format!("[19:00:02 INFO]: > /lp action{id}"));
    }
    session.help.request("lp user Example help");
    session.append("[19:00:03 INFO]: > /lp user Example info".to_owned());
    let known = session.snapshot(0).command_help.unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known["lp"].len(), 25);
    let json = serde_json::to_value(&known["lp"]).unwrap();
    assert!(
        json.as_array()
            .unwrap()
            .contains(&serde_json::json!({"usage":"user <user>"}))
    );
}

#[test]
fn command_help_ignores_chat_plugin_logs_and_unrequested_or_unbounded_output() {
    let mut session = Session::default();
    session.help.request("help");
    for line in [
        "[19:00:01 INFO]: <Player> /fake <item>",
        "[19:00:01 INFO]: [Server] /fake <item>",
        "[19:00:01 INFO]: [Plugin] /fake <item>",
        "[19:00:01 WARN]: /fake <item>",
        "[Server thread/INFO]: [Not Secure] /fake",
        "[Server thread/INFO]: /fake name\n/op user",
        "[Netty/INFO]: /fake <item>",
        "[Server thread/INFO]: /fake <player> \"text\"",
        "[Server thread/INFO]: /fake command;stop",
    ] {
        session.append(line.to_owned());
    }
    session.append(format!("[Server thread/INFO]: /fake {}", "a".repeat(4096)));
    session.help.request("list");
    session.append("[Server thread/INFO]: /late <player>".to_owned());
    session.help.request("help skybase create Example");
    session.append("[Server thread/INFO]: /skybase create Example [public]".to_owned());
    assert!(session.snapshot(0).command_help.is_none());
}
