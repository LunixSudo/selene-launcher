use std::fs;

use super::*;

fn example_list() -> AccountList {
    AccountList {
        accounts: ["Alex", "Sam"]
            .map(|name| Account {
                id: name.to_lowercase(),
                name: name.to_owned(),
                skin: None,
            })
            .into(),
        active: Some("alex".into()),
    }
}

#[test]
fn an_unreadable_list_is_preserved_and_can_be_reloaded() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("accounts.json");
    fs::write(&path, b"{").unwrap();
    let accounts = Accounts::new(path.clone());
    assert!(accounts.set_active("sam").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"{");
    write_list(&path, &example_list()).unwrap();
    accounts.set_active("sam").unwrap();
    assert_eq!(accounts.list().unwrap().active.as_deref(), Some("sam"));
}

#[test]
fn a_failed_switch_keeps_the_active_account() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("accounts.json");
    write_list(&path, &example_list()).unwrap();
    let accounts = Accounts::new(path.clone());
    assert_eq!(accounts.list().unwrap(), example_list());
    fs::rename(&path, root.path().join("old.json")).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(accounts.set_active("sam").is_err());
    assert_eq!(accounts.list().unwrap(), example_list());
}

#[test]
fn a_stale_account_selection_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("accounts.json");
    write_list(&path, &example_list()).unwrap();
    let accounts = Accounts::new(path);
    assert!(matches!(
        accounts.set_active("unknown"),
        Err(CommandError::NotSignedIn)
    ));
    assert_eq!(accounts.list().unwrap(), example_list());
}

fn assert_pending<T>(future: std::pin::Pin<&mut impl Future<Output = T>>) {
    use std::task::{Context, Waker};
    assert!(
        future
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
}

#[tokio::test]
async fn cancelling_after_verification_discards_a_pending_name_request() {
    let root = tempfile::tempdir().unwrap();
    let accounts = Accounts::new(root.path().join("accounts.json"));
    let held = accounts.unnamed.lock().await;
    let expires_at = SystemTime::now() + Duration::from_hours(1);
    let tokens = MicrosoftTokens {
        access_token: String::new(),
        refresh_token: String::new(),
        expires_at,
    };
    let game = MinecraftToken {
        access_token: String::new(),
        expires_at,
    };
    let (cancel, cancelled) = oneshot::channel();
    let verified = std::future::ready(Ok((tokens, game, None)));
    let mut sign_in = std::pin::pin!(accounts.complete_sign_in(cancelled, verified));
    assert_pending(sign_in.as_mut());
    let _ = cancel.send(());
    drop(held);
    assert!(matches!(sign_in.await, Err(CommandError::SignInCancelled)));
    assert!(accounts.unnamed.lock().await.is_none());
}

async fn signed_in(root: &Path) -> Accounts {
    let path = root.join("accounts.json");
    let list = example_list();
    write_list(&path, &list).unwrap();
    let accounts = Accounts::new(path);
    let mut sessions = accounts.sessions.lock().await;
    for account in list.accounts {
        sessions.insert(
            account.id.clone(),
            MinecraftSession {
                access_token: String::new(),
                expires_at: SystemTime::now() + Duration::from_hours(1),
                profile: Profile {
                    id: account.id,
                    name: account.name,
                    skins: vec![],
                    capes: vec![],
                },
            },
        );
    }
    drop(sessions);
    accounts
}

#[tokio::test]
async fn a_late_profile_refresh_cannot_undo_a_change() {
    let root = tempfile::tempdir().unwrap();
    let accounts = signed_in(root.path()).await;
    let client = Client::new();
    let profile = accounts.session(&client).await.unwrap().profile;
    let mut changed = profile.clone();
    changed.name = "Winter".to_owned();
    let (reply, request) = oneshot::channel();
    let mut refresh = std::pin::pin!(
        accounts.with_profile(&client, "alex", async |_| { Ok(request.await.unwrap()) })
    );
    assert_pending(refresh.as_mut());
    let mut edit = std::pin::pin!(accounts.with_profile(&client, "alex", async |_| Ok(changed)));
    assert_pending(edit.as_mut());
    reply.send(profile).unwrap();
    refresh.await.unwrap();
    edit.await.unwrap();
    assert_eq!(
        accounts.session(&client).await.unwrap().profile.name,
        "Winter"
    );
    assert_eq!(accounts.list().unwrap().accounts[0].name, "Winter");
}

#[tokio::test]
async fn a_profile_update_cannot_be_sent_for_the_wrong_player() {
    let root = tempfile::tempdir().unwrap();
    let accounts = signed_in(root.path()).await;
    let client = Client::new();
    accounts.set_active("sam").unwrap();
    let result = accounts
        .with_profile(&client, "alex", async |_| {
            panic!("a stale request reached the service")
        })
        .await;
    assert!(matches!(result, Err(CommandError::Cancelled)));
    assert_eq!(accounts.session(&client).await.unwrap().profile.name, "Sam");
}

#[tokio::test]
async fn a_launch_waiting_for_a_session_stops_when_the_player_switches() {
    let root = tempfile::tempdir().unwrap();
    let accounts = signed_in(root.path()).await;
    let sessions = accounts.sessions.lock().await;
    let client = Client::new();
    let mut launch = std::pin::pin!(accounts.launch_account(&client));
    assert_pending(launch.as_mut());
    accounts.set_active("sam").unwrap();
    drop(sessions);
    assert!(matches!(launch.await, Err(CommandError::Cancelled)));
}

#[test]
fn a_list_too_large_to_read_cannot_replace_the_previous_file() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("accounts.json");
    let mut list = example_list();
    write_list(&path, &list).unwrap();
    list.accounts[0].skin = Some("x".repeat(usize::try_from(MAX_ACCOUNT_LIST).unwrap()));
    assert!(write_list(&path, &list).is_err());
    assert_eq!(read_list(&path).unwrap(), example_list());
}

#[test]
fn browser_tokens_remain_usable_and_old_broker_references_require_sign_in() {
    assert_eq!(
        super::decode_refresh_token(b"refresh".to_vec()).unwrap(),
        "refresh"
    );
    assert!(super::decode_refresh_token(b"\0WAM\0id".to_vec()).is_err());
    assert!(super::decode_refresh_token(Vec::new()).is_err());
}
