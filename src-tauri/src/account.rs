use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use keyring::Entry;
use reqwest::Client;
use selene_core::auth::{
    self, AuthError, LoginRequest, MicrosoftTokens, MinecraftSession, MinecraftToken, Profile,
};
use selene_core::launch::LaunchAccount;
use selene_core::names::{self, NameChange, NameStatus};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::error::{CommandError, CommandResult};
use crate::installation::INSTALLATION;

const SIGN_IN_TIMEOUT: Duration = Duration::from_mins(10);
const MAX_ACCOUNT_LIST: u64 = 8 * 1024 * 1024;
/// Sessions this close to expiring are renewed before launch so the game never gets a stale one.
const EXPIRY_MARGIN: Duration = Duration::from_mins(5);

fn expired() -> CommandError {
    selene_core::Error::from(AuthError::SessionExpired).into()
}

/// The account list contains display data. Renewal credentials stay in the system
/// credential store and game sessions live in memory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    /// Texture URL of the current skin, for the player head in the title bar.
    #[serde(default)]
    pub skin: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountList {
    pub accounts: Vec<Account>,
    pub active: Option<String>,
}

pub struct Accounts {
    path: PathBuf,
    list: Mutex<Option<AccountList>>,
    sessions: tokio::sync::Mutex<HashMap<String, MinecraftSession>>,
    cancel_sign_in: Mutex<Option<oneshot::Sender<()>>>,
    profile_request: tokio::sync::Mutex<()>,
    /// A sign-in that stopped because the account owns the game but has no player yet. It
    /// finishes once a name is picked; the tokens stay in memory only.
    unnamed: tokio::sync::Mutex<Option<(MicrosoftTokens, MinecraftToken)>>,
}

impl Accounts {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            list: Mutex::new(None),
            sessions: tokio::sync::Mutex::new(HashMap::new()),
            cancel_sign_in: Mutex::new(None),
            profile_request: tokio::sync::Mutex::new(()),
            unnamed: tokio::sync::Mutex::new(None),
        }
    }

    fn current<'a>(&self, cache: &'a mut Option<AccountList>) -> CommandResult<&'a AccountList> {
        if let Some(list) = cache {
            return Ok(list);
        }
        Ok(cache.insert(read_list(&self.path)?))
    }

    pub fn list(&self) -> CommandResult<AccountList> {
        self.current(&mut lock(&self.list)).cloned()
    }

    pub async fn sign_in(
        &self,
        client: &Client,
        open: impl FnOnce(&str) -> CommandResult<()>,
    ) -> CommandResult<Account> {
        self.current(&mut lock(&self.list))?;
        let (cancel, cancelled) = oneshot::channel();
        if let Some(previous) = lock(&self.cancel_sign_in).replace(cancel) {
            let _ = previous.send(());
        }
        self.unnamed.lock().await.take();
        let verify = async {
            let request = LoginRequest::start().await?;
            open(request.url.as_str())?;
            let login = request.finish(client).await?;
            let token = auth::minecraft_token(client, &login.access_token).await?;
            let profile = match auth::fetch_profile(client, &token.access_token).await {
                Err(selene_core::Error::Auth(AuthError::GameNotOwned))
                    if names::owns_game(client, &token.access_token).await? =>
                {
                    None
                }
                result => Some(result?),
            };
            Ok::<_, CommandError>((login, token, profile))
        };
        self.complete_sign_in(cancelled, verify).await
    }

    async fn complete_sign_in(
        &self,
        cancelled: oneshot::Receiver<()>,
        verify: impl Future<Output = CommandResult<(MicrosoftTokens, MinecraftToken, Option<Profile>)>>,
    ) -> CommandResult<Account> {
        let finish = async {
            let (tokens, token, profile) = tokio::time::timeout(SIGN_IN_TIMEOUT, verify)
                .await
                .map_err(|_| CommandError::SignInCancelled)??;
            let Some(profile) = profile else {
                *self.unnamed.lock().await = Some((tokens, token));
                return Err(CommandError::NeedsPlayerName);
            };
            self.finish_sign_in(&tokens, token, profile).await
        };
        tokio::select! {
            biased;
            _ = cancelled => Err(CommandError::SignInCancelled),
            result = finish => result,
        }
    }

    pub async fn player_name_status(
        &self,
        client: &Client,
        name: &str,
    ) -> CommandResult<NameStatus> {
        let token = match self.unnamed.lock().await.as_ref() {
            Some((_, token)) => token.access_token.clone(),
            None => self.session(client).await?.access_token,
        };
        Ok(names::name_status(client, &token, name).await?)
    }

    /// Gives the player of a sign-in that needed one its name and finishes signing in.
    pub async fn create_player(&self, client: &Client, name: &str) -> CommandResult<Account> {
        let mut unnamed = self.unnamed.lock().await;
        let (_, token) = unnamed.as_ref().ok_or(CommandError::NotSignedIn)?;
        let profile = names::create_profile(client, &token.access_token, name).await?;
        let (tokens, token) = unnamed.take().ok_or(CommandError::NotSignedIn)?;
        drop(unnamed);
        self.finish_sign_in(&tokens, token, profile).await
    }

    pub async fn name_change(&self, client: &Client) -> CommandResult<NameChange> {
        let token = self.session(client).await?.access_token;
        Ok(names::name_change(client, &token).await?)
    }

    pub async fn change_name(
        &self,
        client: &Client,
        id: &str,
        name: &str,
    ) -> CommandResult<Account> {
        let profile = self
            .with_profile(client, id, async |token| {
                names::change_name(client, token, name).await
            })
            .await?;
        Ok(Account {
            skin: active_skin(&profile),
            id: profile.id,
            name: profile.name,
        })
    }

    async fn finish_sign_in(
        &self,
        tokens: &MicrosoftTokens,
        token: MinecraftToken,
        profile: Profile,
    ) -> CommandResult<Account> {
        let session = MinecraftSession {
            access_token: token.access_token,
            expires_at: token.expires_at,
            profile,
        };
        let account = Account {
            id: session.profile.id.clone(),
            name: session.profile.name.clone(),
            skin: active_skin(&session.profile),
        };

        let mut sessions = self.sessions.lock().await;
        store_refresh_token(&account.id, tokens)?;
        self.update(|list| {
            list.accounts.retain(|known| known.id != account.id);
            list.accounts.push(account.clone());
            list.active = Some(account.id.clone());
            Ok(())
        })?;
        sessions.insert(account.id.clone(), session);
        Ok(account)
    }

    pub async fn cancel_sign_in(&self) {
        if let Some(cancel) = lock(&self.cancel_sign_in).take() {
            let _ = cancel.send(());
        }
        self.unnamed.lock().await.take();
    }

    pub async fn sign_out(&self, id: &str) -> CommandResult<()> {
        let mut sessions = self.sessions.lock().await;
        if !self.list()?.accounts.iter().any(|account| account.id == id) {
            return Err(CommandError::NotSignedIn);
        }
        match credential(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(err) => return Err(err.into()),
        }
        sessions.remove(id);
        self.update(|list| {
            list.accounts.retain(|account| account.id != id);
            if list.active.as_deref() == Some(id) {
                list.active = list.accounts.first().map(|account| account.id.clone());
            }
            Ok(())
        })?;
        Ok(())
    }

    pub fn set_active(&self, id: &str) -> CommandResult<()> {
        self.update(|list| {
            if !list.accounts.iter().any(|account| account.id == id) {
                return Err(CommandError::NotSignedIn);
            }
            list.active = Some(id.to_owned());
            Ok(())
        })
    }

    fn active_id(&self) -> CommandResult<Option<String>> {
        Ok(self.current(&mut lock(&self.list))?.active.clone())
    }

    pub fn check_player(&self, id: &str) -> CommandResult<()> {
        let mut cache = lock(&self.list);
        let selected = match self.current(&mut cache)?.active.as_deref() {
            Some(active) => active == id,
            None => dev_account().is_some_and(|player| player.uuid == id),
        };
        if !selected {
            return Err(CommandError::Cancelled);
        }
        Ok(())
    }

    pub async fn launch_account(&self, client: &Client) -> CommandResult<LaunchAccount> {
        let Some(id) = self.active_id()? else {
            return dev_account().ok_or(CommandError::NotSignedIn);
        };
        match self.session_for(client, &id).await {
            Ok(session) => Ok(LaunchAccount {
                name: session.profile.name,
                uuid: session.profile.id,
                access_token: session.access_token,
                xuid: None,
            }),
            Err(CommandError::Core(selene_core::Error::Http(err))) if err.status().is_none() => {
                self.offline_account(&id)
            }
            Err(err) => Err(err),
        }
    }

    fn offline_account(&self, id: &str) -> CommandResult<LaunchAccount> {
        let mut cache = lock(&self.list);
        let list = self.current(&mut cache)?;
        if list.active.as_deref() != Some(id) {
            return Err(CommandError::Cancelled);
        }
        let account = list
            .accounts
            .iter()
            .find(|account| account.id == id)
            .ok_or(CommandError::NotSignedIn)?;
        Ok(LaunchAccount {
            name: account.name.clone(),
            uuid: account.id.clone(),
            access_token: "0".into(),
            xuid: None,
        })
    }

    pub async fn session(&self, client: &Client) -> CommandResult<MinecraftSession> {
        let id = self.active_id()?.ok_or(CommandError::NotSignedIn)?;
        self.session_for(client, &id).await
    }

    pub(crate) async fn session_for(
        &self,
        client: &Client,
        id: &str,
    ) -> CommandResult<MinecraftSession> {
        let mut sessions = self.sessions.lock().await;
        self.check_player(id)?;
        if let Some(session) = sessions.get(id)
            && session.expires_at > SystemTime::now() + EXPIRY_MARGIN
        {
            return Ok(session.clone());
        }
        let refreshed = self.refresh_session(client, id).await;
        self.check_player(id)?;
        let session = refreshed?;
        sessions.insert(id.to_owned(), session.clone());
        Ok(session)
    }

    async fn refresh_session(&self, client: &Client, id: &str) -> CommandResult<MinecraftSession> {
        let refresh_token = saved_refresh_token(id)?;
        let tokens = auth::refresh(client, &refresh_token).await?;
        // Microsoft can rotate the refresh token before Minecraft accepts the login.
        store_refresh_token(id, &tokens)?;
        let session = auth::minecraft_login(client, &tokens.access_token).await?;
        if session.profile.id != id {
            return Err(expired());
        }
        self.remember(&session.profile)?;
        Ok(session)
    }

    /// Keep a slow refresh from overwriting a subsequent skin, cape or name change.
    pub async fn with_profile(
        &self,
        client: &Client,
        id: &str,
        request: impl AsyncFnOnce(&str) -> selene_core::Result<Profile>,
    ) -> CommandResult<Profile> {
        let _request = self.profile_request.lock().await;
        let session = self.session_for(client, id).await?;
        let profile = request(&session.access_token).await?;
        if profile.id != id {
            return Err(expired());
        }
        let mut sessions = self.sessions.lock().await;
        let cached = sessions.get_mut(id).ok_or(CommandError::Cancelled)?;
        if cached.access_token != session.access_token {
            return Err(CommandError::Cancelled);
        }
        self.remember(&profile)?;
        cached.profile.clone_from(&profile);
        Ok(profile)
    }

    /// The name and skin can change on minecraft.net too, so they are taken from every
    /// fresh profile.
    fn remember(&self, profile: &Profile) -> CommandResult<()> {
        self.update(|list| {
            for account in list
                .accounts
                .iter_mut()
                .filter(|account| account.id == profile.id)
            {
                account.name.clone_from(&profile.name);
                account.skin = active_skin(profile);
            }
            Ok(())
        })
    }

    fn update(
        &self,
        change: impl FnOnce(&mut AccountList) -> CommandResult<()>,
    ) -> CommandResult<()> {
        let mut cache = lock(&self.list);
        let current = self.current(&mut cache)?;
        let mut next = current.clone();
        change(&mut next)?;
        if &next != current {
            write_list(&self.path, &next)?;
            *cache = Some(next);
        }
        Ok(())
    }
}

fn read_list(path: &Path) -> CommandResult<AccountList> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Err(io::Error::from(io::ErrorKind::InvalidData).into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(AccountList::default()),
        Err(err) => return Err(err.into()),
    }
    let file = std::fs::File::open(path)?;
    let bytes = selene_core::fs::read_limited(file, MAX_ACCOUNT_LIST)?;
    let list: AccountList = serde_json::from_slice(&bytes).map_err(selene_core::Error::from)?;
    if let Some(id) = &list.active
        && !list.accounts.iter().any(|account| &account.id == id)
    {
        return Err(io::Error::from(io::ErrorKind::InvalidData).into());
    }
    Ok(list)
}

fn write_list(path: &Path, list: &AccountList) -> CommandResult<()> {
    let bytes = serde_json::to_vec_pretty(list).map_err(selene_core::Error::from)?;
    if bytes.len() as u64 > MAX_ACCOUNT_LIST {
        return Err(io::Error::from(io::ErrorKind::InvalidData).into());
    }
    selene_core::fs::write_atomic_blocking(path, &bytes)?;
    Ok(())
}

fn active_skin(profile: &Profile) -> Option<String> {
    profile
        .skins
        .iter()
        .find(|skin| skin.state == "ACTIVE")
        .map(|skin| skin.url.clone())
}

/// Removes the saved renewal credentials from the system credential store. The
/// uninstaller asks for it when the player deletes everything, since the store outlives it.
pub fn forget_all(path: &Path) {
    let Ok(list) = read_list(path) else {
        return;
    };
    for account in list.accounts {
        if let Ok(entry) = credential(&account.id) {
            let _ = entry.delete_credential();
        }
    }
}

fn credential(id: &str) -> CommandResult<Entry> {
    Ok(Entry::new(&INSTALLATION.service, id)?)
}

/// A credential that went missing, for example cleared in Windows Credential Manager, asks
/// for a new sign-in instead of reading as a failure of the credential store itself.
fn saved_refresh_token(id: &str) -> CommandResult<String> {
    let secret = match credential(id)?.get_secret() {
        Ok(secret) => secret,
        Err(keyring::Error::NoEntry) => return Err(expired()),
        Err(err) => return Err(err.into()),
    };
    decode_refresh_token(secret)
}

fn decode_refresh_token(secret: Vec<u8>) -> CommandResult<String> {
    // A previous preview stored Windows broker references with a NUL prefix.
    if secret.is_empty() || secret.contains(&0) {
        return Err(expired());
    }
    String::from_utf8(secret).map_err(|_| expired())
}

fn store_refresh_token(id: &str, tokens: &MicrosoftTokens) -> CommandResult<()> {
    // Stored as UTF-8 bytes: Windows caps a credential at 2560 bytes, and a UTF-16 password
    // would only leave room for half as many characters.
    credential(id)?.set_secret(tokens.refresh_token.as_bytes())?;
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Debug builds can start singleplayer without signing in while the app waits for Mojang's
/// approval: set `SELENE_DEV_PLAYER` to a player name. Release builds never include this.
#[cfg(debug_assertions)]
fn dev_account() -> Option<LaunchAccount> {
    let name = std::env::var("SELENE_DEV_PLAYER").ok()?;
    Some(LaunchAccount {
        name,
        uuid: "00000000000000000000000000000000".into(),
        access_token: "0".into(),
        xuid: None,
    })
}

#[cfg(not(debug_assertions))]
fn dev_account() -> Option<LaunchAccount> {
    None
}

#[cfg(test)]
mod tests;
