use std::path::Path;
use std::time::Duration;

use super::{Engine, completions};

pub(super) const DRAFT: &str = "SELENE_TAB_ONLY_ЧЕРНОВИК";

pub(super) fn install(dir: &Path, engine: Engine) -> bool {
    if engine != Engine::Paper
        || std::env::var("SELENE_TEST_PAPER_COMPLETIONS").as_deref() != Ok("yes")
    {
        return false;
    }
    let jar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/SeleneCompletions.jar");
    std::fs::copy(jar, dir.join(completions::PLUGIN))
        .expect("Build the test plugin with scripts/paper-completions.py first");
    true
}

pub(super) async fn check_suggestions(listener: completions::Listener) {
    let (notify, mut events) = tokio::sync::mpsc::channel(2);
    let connection = tokio::spawn(listener.serve(move |event| {
        notify.try_send(event).unwrap();
    }));
    let client = tokio::time::timeout(Duration::from_secs(8), events.recv())
        .await
        .expect("Paper did not connect")
        .flatten()
        .expect("Paper disconnected");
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
    let matches = client.suggest(format!("say {DRAFT}")).await.unwrap();
    assert_eq!(matches, Vec::<String>::new());
    drop(client);
    connection.await.unwrap();
    assert!(events.recv().await.unwrap().is_none());
    eprintln!("Paper: checked LuckPerms, nested and vanilla suggestions without dispatch");
}
