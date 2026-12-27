//! Sets or changes a player name through the same Minecraft Services calls as the official launcher
//! and minecraft.net.

use jiff::{SignedDuration, Timestamp};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Result;
use crate::auth::{AuthError, MINECRAFT_PROFILE_URL, Profile, parse_response, send_to_services};

const ENTITLEMENTS_URL: &str = "https://api.minecraftservices.com/entitlements/mcstore";
/// Mojang allows one name change every 30 days.
const NAME_CHANGE_COOLDOWN: SignedDuration = SignedDuration::from_hours(30 * 24);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NameStatus {
    Available,
    Taken,
    /// The name is blocked, has the wrong length or contains characters outside letters, digits and
    /// `_`.
    NotAllowed,
}

/// Checks the name locally before asking the server. It must contain 3 to 16 characters from `a-z`,
/// `A-Z`, `0-9` and `_`.
pub fn is_valid_name(name: &str) -> bool {
    (3..=16).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[derive(Deserialize)]
struct Availability {
    status: String,
}

pub async fn name_status(client: &Client, token: &str, name: &str) -> Result<NameStatus> {
    if !is_valid_name(name) {
        return Ok(NameStatus::NotAllowed);
    }
    let url = format!("{MINECRAFT_PROFILE_URL}/name/{name}/available");
    let response = send_to_services(|| Ok(client.get(&url).bearer_auth(token))).await?;
    let availability: Availability = parse_response(response, "Minecraft Services").await?;
    Ok(match availability.status.as_str() {
        "AVAILABLE" => NameStatus::Available,
        "DUPLICATE" => NameStatus::Taken,
        _ => NameStatus::NotAllowed,
    })
}

#[derive(Deserialize)]
struct Entitlements {
    #[serde(default)]
    items: Vec<Entitlement>,
}

#[derive(Deserialize)]
struct Entitlement {
    name: String,
}

/// Whether the account owns the game. A new owner may still need a player profile.
pub async fn owns_game(client: &Client, token: &str) -> Result<bool> {
    let response = send_to_services(|| Ok(client.get(ENTITLEMENTS_URL).bearer_auth(token))).await?;
    let entitlements: Entitlements = parse_response(response, "Minecraft Services").await?;
    Ok(entitlements
        .items
        .iter()
        .any(|item| matches!(item.name.as_str(), "game_minecraft" | "product_minecraft")))
}

/// Creates a player profile for an owner who hasn't played yet.
pub async fn create_profile(client: &Client, token: &str, name: &str) -> Result<Profile> {
    let body = json!({ "profileName": name });
    let response = send_to_services(|| {
        Ok(client
            .post(MINECRAFT_PROFILE_URL)
            .bearer_auth(token)
            .json(&body))
    })
    .await?;
    name_response(response).await
}

pub async fn change_name(client: &Client, token: &str, name: &str) -> Result<Profile> {
    let url = format!("{MINECRAFT_PROFILE_URL}/name/{name}");
    let response = send_to_services(|| Ok(client.put(&url).bearer_auth(token))).await?;
    name_response(response).await
}

async fn name_response(response: reqwest::Response) -> Result<Profile> {
    match response.status() {
        StatusCode::FORBIDDEN | StatusCode::CONFLICT => Err(AuthError::NameTaken.into()),
        StatusCode::BAD_REQUEST => Err(AuthError::NameNotAllowed.into()),
        _ => parse_response(response, "Minecraft Services").await,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameChange {
    pub allowed: bool,
    /// When the player can change the name again, if they have to wait.
    pub next_change: Option<Timestamp>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NameChangeInfo {
    changed_at: Option<Timestamp>,
    name_change_allowed: bool,
}

pub async fn name_change(client: &Client, token: &str) -> Result<NameChange> {
    let url = format!("{MINECRAFT_PROFILE_URL}/namechange");
    let response = send_to_services(|| Ok(client.get(&url).bearer_auth(token))).await?;
    let info: NameChangeInfo = parse_response(response, "Minecraft Services").await?;
    Ok(NameChange {
        allowed: info.name_change_allowed,
        next_change: info
            .changed_at
            .filter(|_| !info.name_change_allowed)
            .and_then(|changed| changed.checked_add(NAME_CHANGE_COOLDOWN).ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_names_like_the_game() {
        assert!(is_valid_name("Steve_42"));
        assert!(!is_valid_name("ab"));
        assert!(!is_valid_name("seventeen_letters"));
        assert!(!is_valid_name("Стив"));
        assert!(!is_valid_name("no spaces"));
    }
}
