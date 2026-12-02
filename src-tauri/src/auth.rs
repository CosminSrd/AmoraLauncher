use crate::models::{Account, AccountKind, DeviceCodePrompt};
use md5::{Digest, Md5};
use serde::Deserialize;

/// Generates an exact Minecraft-compatible Offline UUID (RFC 4122 Version 3 MD5)
/// matching `UUID.nameUUIDFromBytes(("OfflinePlayer:" + username).getBytes(UTF_8))`.
pub fn generate_offline_uuid(username: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{}", username).as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();

    // Set version to 3 (name-based MD5)
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    // Set variant to IETF RFC 4122
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

pub fn create_offline_account(username: &str) -> Result<Account, String> {
    let trimmed = username.trim();
    if trimmed.len() < 3 || trimmed.len() > 16 {
        return Err("El nick debe tener entre 3 y 16 caracteres.".to_string());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("El nick solo puede contener letras, números y guiones bajos (_).".to_string());
    }

    let uuid = generate_offline_uuid(trimmed);
    Ok(Account {
        id: format!("offline-{}", trimmed.to_lowercase()),
        username: trimmed.to_string(),
        uuid,
        kind: AccountKind::Offline,
        access_token: None,
    })
}

#[derive(Deserialize)]
struct MsDeviceCodeResponse {
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    message: String,
}

/// Starts the Microsoft OAuth 2.0 Device Code flow for Xbox Live / Minecraft Java login.
/// Uses `AMORA_MS_CLIENT_ID` when configured in environment; otherwise returns setup guidance.
pub async fn request_microsoft_device_code(
    client: &reqwest::Client,
) -> Result<DeviceCodePrompt, String> {
    let maybe_client_id = std::env::var("AMORA_MS_CLIENT_ID")
        .ok()
        .filter(|val| !val.trim().is_empty());

    let Some(client_id) = maybe_client_id else {
        return Ok(DeviceCodePrompt {
            user_code: "AMORA-MSA".to_string(),
            verification_uri: "https://www.microsoft.com/link".to_string(),
            expires_in: 900,
            message: "Define AMORA_MS_CLIENT_ID (Azure Entra App Registration con permiso XboxLive.signin) en .env para activar OAuth real con Microsoft.".to_string(),
            configured: false,
        });
    };

    let response = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[
            ("client_id", client_id.as_str()),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|e| format!("Error conectando con Microsoft OAuth: {}", e))?;

    if !response.status().is_success() {
        return Err(format!(
            "Microsoft OAuth respondió con estado HTTP {}",
            response.status()
        ));
    }

    let parsed: MsDeviceCodeResponse = response
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida de Microsoft OAuth: {}", e))?;

    Ok(DeviceCodePrompt {
        user_code: parsed.user_code,
        verification_uri: parsed.verification_uri,
        expires_in: parsed.expires_in,
        message: parsed.message,
        configured: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_minecraft_standard() {
        // Known standard UUID.nameUUIDFromBytes("OfflinePlayer:Notch")
        let uuid = generate_offline_uuid("Notch");
        assert_eq!(uuid, "b50ad385-829d-3141-a216-7e7d7539ba7f");
    }

    #[test]
    fn validates_minecraft_nick_constraints() {
        assert!(create_offline_account("AmoraPlayer_1").is_ok());
        assert!(create_offline_account("ab").is_err());
        assert!(create_offline_account("Invalid Space").is_err());
    }
}
