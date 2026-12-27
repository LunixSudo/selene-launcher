use std::path::Path;
use std::time::Duration;

use super::{Engine, completions};

pub(super) const DRAFT: &str = "SELENE_TAB_ONLY_ЧЕРНОВИК";

pub(super) fn check_installation(dir: &Path, engine: Engine) -> bool {
    if !engine.plugins() || std::env::var("SELENE_TEST_PAPER_COMPLETIONS").as_deref() != Ok("yes") {
        assert!(!dir.join(completions::PLUGIN).exists());
        return false;
    }
    let jar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/SeleneCompletions.jar");
    let installed = std::fs::read(dir.join(completions::PLUGIN))
        .expect("Run the plugin test with --features bundled-paper");
    assert_eq!(installed, std::fs::read(jar).unwrap());
    true
}

pub(super) async fn check_suggestions(listener: completions::Listener) {
    let (notify, mut events) = tokio::sync::mpsc::channel(2);
    let connection = tokio::spawn(listener.serve(std::future::ready(()), move |event| {
        notify.try_send(event).unwrap();
    }));
    let client = tokio::time::timeout(Duration::from_secs(8), events.recv())
        .await
        .expect("Plugin did not connect")
        .flatten()
        .expect("Plugin disconnected");
    // A character outside the BMP takes two UTF-16 code units. The next request should still work.
    let matches = client
        .suggest(format!("say {DRAFT}\u{1f319}"))
        .await
        .unwrap();
    assert_eq!(matches, Vec::<String>::new());
    for (line, expected) in [
        ("lp v", "verbose"),
        ("luckperms verbose ", "record"),
        ("lp user Test permission ", "settemp"),
        ("lp group ", "default"),
        ("execute run lp ", "group"),
        ("gamemode s", "survival"),
    ] {
        let options = client.suggest(line.to_owned()).await.unwrap();
        assert!(
            options.iter().any(|label| label == expected),
            "{line}: {options:?}"
        );
    }
    drop(client);
    connection.await.unwrap();
    assert!(events.recv().await.unwrap().is_none());
    eprintln!("Plugin: checked LuckPerms, nested and vanilla suggestions without dispatch");
}
