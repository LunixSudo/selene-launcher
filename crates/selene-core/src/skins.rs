//! Skins and capes: changing them on the Minecraft profile, and a local library of skin
//! files to switch between.

mod library;

pub use library::SkinLibrary;

use reqwest::Client;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::{self, MINECRAFT_PROFILE_URL, Profile};
use crate::{Error, Result, http};

const SERVICE: &str = "Minecraft Services";
const MAX_SKIN_BYTES: usize = 1024 * 1024;

/// The arm model a skin is drawn for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Variant {
    #[default]
    Classic,
    Slim,
}

impl Variant {
    fn api_name(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Slim => "slim",
        }
    }

    /// Minecraft Services writes these in upper case, the request takes lower case.
    pub fn from_api(name: &str) -> Self {
        if name.eq_ignore_ascii_case("slim") {
            Self::Slim
        } else {
            Self::Classic
        }
    }
}

/// A skin file the user added to the launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSkin {
    /// SHA-1 of the file, so the same skin is never stored twice.
    pub id: String,
    pub name: String,
    pub variant: Variant,
}

/// Makes `png` the profile's skin and returns the updated profile.
pub async fn upload_skin(
    client: &Client,
    token: &str,
    variant: Variant,
    png: Vec<u8>,
) -> Result<Profile> {
    check_skin(&png)?;
    // A multipart body can only be sent once, so every attempt builds its own.
    let response = auth::send_to_services(|| {
        let file = Part::bytes(png.clone())
            .file_name("skin.png")
            .mime_str("image/png")?;
        let form = Form::new()
            .text("variant", variant.api_name())
            .part("file", file);
        Ok(client
            .post(format!("{MINECRAFT_PROFILE_URL}/skins"))
            .bearer_auth(token)
            .multipart(form))
    })
    .await?;
    auth::parse_response(response, SERVICE).await
}

/// Goes back to the default skin the game picks for the account.
pub async fn reset_skin(client: &Client, token: &str) -> Result<Profile> {
    let response = auth::send_to_services(|| {
        Ok(client
            .delete(format!("{MINECRAFT_PROFILE_URL}/skins/active"))
            .bearer_auth(token))
    })
    .await?;
    auth::parse_response(response, SERVICE).await
}

/// Shows one of the capes the account owns, or hides the cape with `None`.
pub async fn set_cape(client: &Client, token: &str, cape_id: Option<&str>) -> Result<Profile> {
    let url = format!("{MINECRAFT_PROFILE_URL}/capes/active");
    let response = auth::send_to_services(|| {
        let request = match cape_id {
            Some(id) => client.put(&url).json(&json!({ "capeId": id })),
            None => client.delete(&url),
        };
        Ok(request.bearer_auth(token))
    })
    .await?;
    auth::parse_response(response, SERVICE).await
}

pub async fn download_skin(client: &Client, url: &str) -> Result<Vec<u8>> {
    if !url.starts_with("https://textures.minecraft.net/") {
        return Err(Error::InvalidSkin);
    }
    http::checked_get_with_retry(client, vec![url.to_owned()], None, |response| {
        http::read_body(client, response, MAX_SKIN_BYTES, "a skin larger than 1 MiB")
    })
    .await
}

fn check_skin(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_SKIN_BYTES {
        return Err(Error::InvalidSkin);
    }
    let mut decoder = png::Decoder::new_with_limits(
        std::io::Cursor::new(bytes),
        png::Limits {
            bytes: MAX_SKIN_BYTES,
        },
    );
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut image = decoder.read_info().map_err(|_| Error::InvalidSkin)?;
    let info = image.info();
    if info.width != 64 || !matches!(info.height, 32 | 64) || info.animation_control.is_some() {
        return Err(Error::InvalidSkin);
    }
    let size = image.output_buffer_size().ok_or(Error::InvalidSkin)?;
    image
        .next_frame(&mut vec![0; size])
        .map_err(|_| Error::InvalidSkin)?;
    image.finish().map_err(|_| Error::InvalidSkin)?;
    Ok(())
}

#[cfg(test)]
mod tests;
