use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use selene_core::auth::{self, Profile};
use selene_core::skins::{self, SavedSkin, SkinLibrary, Variant};
use serde::Serialize;
use tauri::State;

use crate::error::CommandResult;
use crate::state::Launcher;

/// The skin and capes the active account has on its Minecraft profile.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinProfile {
    id: String,
    name: String,
    skin: Option<ActiveSkin>,
    capes: Vec<Cape>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSkin {
    url: String,
    variant: Variant,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cape {
    id: String,
    name: String,
    url: String,
    active: bool,
}

#[tauri::command]
pub async fn skin_profile(
    launcher: State<'_, Launcher>,
    account_id: String,
) -> CommandResult<SkinProfile> {
    let client = &launcher.client;
    let profile = launcher
        .accounts
        .with_profile(client, &account_id, async |token| {
            auth::fetch_profile(client, token).await
        })
        .await?;
    Ok(profile.into())
}

#[tauri::command]
pub async fn apply_skin(
    launcher: State<'_, Launcher>,
    account_id: String,
    id: String,
) -> CommandResult<SkinProfile> {
    let (variant, png) = library(&launcher, move |skins| skins.for_upload(&id)).await?;
    let client = &launcher.client;
    let profile = launcher
        .accounts
        .with_profile(client, &account_id, async |token| {
            skins::upload_skin(client, token, variant, png).await
        })
        .await?;
    Ok(profile.into())
}

#[tauri::command]
pub async fn reset_skin(
    launcher: State<'_, Launcher>,
    account_id: String,
) -> CommandResult<SkinProfile> {
    let client = &launcher.client;
    let profile = launcher
        .accounts
        .with_profile(client, &account_id, async |token| {
            skins::reset_skin(client, token).await
        })
        .await?;
    Ok(profile.into())
}

#[tauri::command]
pub async fn set_cape(
    launcher: State<'_, Launcher>,
    account_id: String,
    id: Option<String>,
) -> CommandResult<SkinProfile> {
    let client = &launcher.client;
    let profile = launcher
        .accounts
        .with_profile(client, &account_id, async |token| {
            skins::set_cape(client, token, id.as_deref()).await
        })
        .await?;
    Ok(profile.into())
}

async fn library<T: Send + 'static>(
    launcher: &Launcher,
    work: impl FnOnce(&SkinLibrary) -> selene_core::Result<T> + Send + 'static,
) -> CommandResult<T> {
    let skins = launcher.skins.clone();
    Ok(tokio::task::spawn_blocking(move || work(&skins))
        .await
        .map_err(std::io::Error::other)??)
}

#[tauri::command]
pub async fn saved_skins(launcher: State<'_, Launcher>) -> CommandResult<Vec<SavedSkin>> {
    library(&launcher, SkinLibrary::list).await
}

#[tauri::command]
pub async fn skin_image(launcher: State<'_, Launcher>, id: String) -> CommandResult<String> {
    library(&launcher, move |skins| {
        let png = skins.read(&id)?;
        Ok(format!("data:image/png;base64,{}", STANDARD.encode(png)))
    })
    .await
}

#[tauri::command]
pub async fn add_skin(
    launcher: State<'_, Launcher>,
    path: PathBuf,
    variant: Variant,
) -> CommandResult<SavedSkin> {
    library(&launcher, move |skins| skins.import(&path, variant)).await
}

#[tauri::command]
pub async fn save_current_skin(
    launcher: State<'_, Launcher>,
    account_id: String,
    url: String,
) -> CommandResult<SavedSkin> {
    let profile = launcher
        .accounts
        .session_for(&launcher.client, &account_id)
        .await?
        .profile;
    let skin = profile
        .skins
        .iter()
        .find(|skin| skin.state == "ACTIVE" && skin.url == url)
        .ok_or(selene_core::Error::InvalidSkin)?;
    let variant = Variant::from_api(&skin.variant);
    let png = skins::download_skin(&launcher.client, &skin.url).await?;
    library(&launcher, move |skins| {
        skins.add(&png, &profile.name, variant)
    })
    .await
}

#[tauri::command]
pub async fn set_skin_variant(
    launcher: State<'_, Launcher>,
    id: String,
    variant: Variant,
) -> CommandResult<()> {
    library(&launcher, move |skins| skins.set_variant(&id, variant)).await
}

#[tauri::command]
pub async fn remove_skin(
    launcher: State<'_, Launcher>,
    id: String,
    keep_file: bool,
) -> CommandResult<()> {
    library(&launcher, move |skins| {
        if keep_file {
            skins.forget(&id)
        } else {
            skins.recycle(&id, super::saves::recycle)
        }
    })
    .await
}

impl From<Profile> for SkinProfile {
    fn from(profile: Profile) -> Self {
        let skin = profile
            .skins
            .into_iter()
            .find(|skin| skin.state == "ACTIVE")
            .map(|skin| ActiveSkin {
                variant: Variant::from_api(&skin.variant),
                url: skin.url,
            });
        let capes = profile
            .capes
            .into_iter()
            .map(|cape| Cape {
                active: cape.state == "ACTIVE",
                id: cape.id,
                name: cape.alias,
                url: cape.url,
            })
            .collect();
        Self {
            id: profile.id,
            name: profile.name,
            skin,
            capes,
        }
    }
}
