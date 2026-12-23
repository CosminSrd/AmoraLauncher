use crate::models::{Account, AccountKind, DeviceCodePrompt};
use chrono::Utc;
use md5::{Digest, Md5};
use serde::Deserialize;
use serde_json::json;

/// Generates an exact Minecraft-compatible Offline UUID (RFC 4122 Version 3 MD5)
/// matching `UUID.nameUUIDFromBytes(("OfflinePlayer:" + username).getBytes(UTF_8))`.
pub fn generate_offline_uuid(username: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{}", username).as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();

    bytes[6] = (bytes[6] & 0x0f) | 0x30;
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
        refresh_token: None,
        expires_at: None,
        ms_client_id: None,
        xuid: None,
    })
}

#[derive(Deserialize)]
struct MsDeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
    message: String,
}

fn default_interval() -> u64 {
    5
}

fn resolve_client_id(custom_client_id: Option<&str>) -> Option<String> {
    custom_client_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("AMORA_MS_CLIENT_ID")
                .ok()
                .filter(|val| !val.trim().is_empty())
        })
}

/// Step 1: Starts Microsoft OAuth 2.0 Device Code flow for Xbox Live / Minecraft Java login.
pub async fn request_microsoft_device_code(
    client: &reqwest::Client,
    custom_client_id: Option<&str>,
) -> Result<DeviceCodePrompt, String> {
    let Some(client_id) = resolve_client_id(custom_client_id) else {
        return Ok(DeviceCodePrompt {
            user_code: String::new(),
            device_code: String::new(),
            verification_uri: "https://www.microsoft.com/link".to_string(),
            expires_in: 900,
            interval: 5,
            message: "Introduce tu Azure Entra Client ID (app pública con permiso XboxLive.signin) o defínelo en AMORA_MS_CLIENT_ID.".to_string(),
            configured: false,
            client_id: String::new(),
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
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Microsoft OAuth rechazó el Client ID: {}", body));
    }

    let parsed: MsDeviceCodeResponse = response
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida de Microsoft OAuth: {}", e))?;

    Ok(DeviceCodePrompt {
        user_code: parsed.user_code,
        device_code: parsed.device_code,
        verification_uri: parsed.verification_uri,
        expires_in: parsed.expires_in,
        interval: parsed.interval.max(3),
        message: parsed.message,
        configured: true,
        client_id,
    })
}

#[derive(Deserialize)]
struct MsTokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct XblResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XblDisplayClaims,
}

#[derive(Deserialize)]
struct XblDisplayClaims {
    xui: Vec<XblXui>,
}

#[derive(Deserialize)]
struct XblXui {
    uhs: String,
    #[serde(default)]
    xid: Option<String>,
}

#[derive(Deserialize)]
struct XstsErrorResp {
    #[serde(rename = "XErr")]
    xerr: Option<u64>,
}

#[derive(Deserialize)]
struct McLoginResponse {
    access_token: String,
    expires_in: i64,
}

#[derive(Deserialize)]
struct McProfileResponse {
    id: String,
    name: String,
}

fn format_hyphenated_uuid(raw: &str) -> String {
    let clean = raw.replace('-', "");
    if clean.len() == 32 && clean.is_ascii() {
        format!(
            "{}-{}-{}-{}-{}",
            &clean[0..8],
            &clean[8..12],
            &clean[12..16],
            &clean[16..20],
            &clean[20..32]
        )
    } else {
        raw.to_string()
    }
}

/// Steps 2–5: Exchanges a Microsoft Access Token through Xbox Live -> XSTS -> Minecraft Services -> Profile.
async fn exchange_msa_to_minecraft(
    client: &reqwest::Client,
    msa_access_token: &str,
    msa_refresh_token: Option<String>,
    client_id: String,
) -> Result<Account, String> {
    // Step 2: Xbox Live User Authenticate
    let xbl_resp = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .header("Accept", "application/json")
        .json(&json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={}", msa_access_token)
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|e| format!("Error autenticando en Xbox Live: {}", e))?;

    if !xbl_resp.status().is_success() {
        return Err(format!("Xbox Live devolvió HTTP {}", xbl_resp.status()));
    }

    let xbl: XblResponse = xbl_resp
        .json()
        .await
        .map_err(|e| format!("Respuesta Xbox Live inválida: {}", e))?;
    let (uhs, xuid) = xbl
        .display_claims
        .xui
        .first()
        .map(|x| (x.uhs.clone(), x.xid.clone()))
        .ok_or_else(|| "Xbox Live no devolvió userhash (uhs)".to_string())?;

    // Step 3: XSTS Authorize
    let xsts_resp = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .header("Accept", "application/json")
        .json(&json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl.token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|e| format!("Error autorizando XSTS: {}", e))?;

    if !xsts_resp.status().is_success() {
        let err_json = xsts_resp.json::<XstsErrorResp>().await.ok();
        let friendly = match err_json.and_then(|e| e.xerr) {
            Some(2148916227) => "Esta cuenta ha sido suspendida o bloqueada por Xbox.",
            Some(2148916233) => "Esta cuenta Microsoft no tiene un perfil de Xbox creado. Entra una vez en xbox.com para crearlo.",
            Some(2148916235) => "Xbox Live no está disponible en tu país o región.",
            Some(2148916236) | Some(2148916237) => "Esta cuenta requiere verificación de edad adulta en xbox.com.",
            Some(2148916238) => "Cuenta de menor de edad: un adulto debe añadirla a una familia de Microsoft.",
            _ => "Xbox XSTS rechazó la autorización de la cuenta.",
        };
        return Err(friendly.to_string());
    }

    let xsts: XblResponse = xsts_resp
        .json()
        .await
        .map_err(|e| format!("Respuesta XSTS inválida: {}", e))?;

    // Step 4: Minecraft Services Login with Xbox
    let mc_login_resp = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({
            "identityToken": format!("XBL3.0 x={};{}", uhs, xsts.token)
        }))
        .send()
        .await
        .map_err(|e| format!("Error iniciando sesión en Minecraft Services: {}", e))?;

    if !mc_login_resp.status().is_success() {
        return Err(format!(
            "Minecraft Services rechazó el inicio de sesión (HTTP {})",
            mc_login_resp.status()
        ));
    }

    let mc_login: McLoginResponse = mc_login_resp
        .json()
        .await
        .map_err(|e| format!("Token de Minecraft inválido: {}", e))?;

    // Step 5: Fetch official Minecraft Java Profile
    let profile_resp = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&mc_login.access_token)
        .send()
        .await
        .map_err(|e| format!("Error obteniendo perfil de Minecraft: {}", e))?;

    if !profile_resp.status().is_success() {
        return Err(
            "Esta cuenta Microsoft no tiene Minecraft Java Edition comprado o activo en Game Pass."
                .to_string(),
        );
    }

    let profile: McProfileResponse = profile_resp
        .json()
        .await
        .map_err(|e| format!("Perfil de Minecraft inválido: {}", e))?;

    let uuid = format_hyphenated_uuid(&profile.id);
    let expires_at = Utc::now().timestamp() + mc_login.expires_in.saturating_sub(300);

    Ok(Account {
        id: format!("msa-{}", uuid),
        username: profile.name,
        uuid,
        kind: AccountKind::Microsoft,
        access_token: Some(mc_login.access_token),
        refresh_token: msa_refresh_token,
        expires_at: Some(expires_at),
        ms_client_id: Some(client_id),
        xuid,
    })
}

/// Polls Microsoft OAuth token endpoint until the user finishes signing in on microsoft.com/link,
/// honoring `expires_in`, RFC 8628 `slow_down`, and an optional cancellation flag.
pub async fn complete_microsoft_device_login(
    client: &reqwest::Client,
    client_id: &str,
    device_code: &str,
    interval_secs: u64,
    expires_in_secs: u64,
    cancel_flag: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> Result<Account, String> {
    let mut wait_secs = interval_secs.clamp(3, 30);
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_secs(expires_in_secs.clamp(60, 900));

    while std::time::Instant::now() < deadline {
        if cancel_flag
            .as_ref()
            .is_some_and(|f| f.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Err("Inicio de sesión cancelado por el usuario.".to_string());
        }

        let resp = client
            .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", device_code),
            ])
            .send()
            .await
            .map_err(|e| format!("Error consultando estado de login Microsoft: {}", e))?;

        let status = resp.status();
        let raw_text = resp
            .text()
            .await
            .map_err(|e| format!("Error leyendo respuesta token Microsoft: {}", e))?;
        let token_body: MsTokenResponse = serde_json::from_str(&raw_text).map_err(|_| {
            format!(
                "Microsoft OAuth devolvió respuesta inesperada (HTTP {})",
                status.as_u16()
            )
        })?;

        if let Some(access_token) = token_body.access_token {
            return exchange_msa_to_minecraft(
                client,
                &access_token,
                token_body.refresh_token,
                client_id.to_string(),
            )
            .await;
        }

        match token_body.error.as_deref() {
            Some("authorization_pending") | None => {
                tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
            }
            Some("slow_down") => {
                // RFC 8628 requires permanently increasing the polling interval by 5 seconds
                wait_secs = (wait_secs + 5).min(30);
                tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
            }
            Some("expired_token") => {
                return Err("El código ha expirado. Genera uno nuevo para iniciar sesión.".to_string());
            }
            Some("authorization_declined") => {
                return Err("Inicio de sesión cancelado en Microsoft.".to_string());
            }
            Some(other) => {
                return Err(token_body
                    .error_description
                    .unwrap_or_else(|| format!("Error OAuth Microsoft: {}", other)));
            }
        }
    }

    Err("Tiempo de espera agotado esperando confirmación en microsoft.com/link.".to_string())
}

/// Silently refreshes an expiring Microsoft/Minecraft token using the persisted `refresh_token`.
pub async fn refresh_microsoft_account_if_needed(
    client: &reqwest::Client,
    account: &Account,
) -> Result<Option<Account>, String> {
    if account.kind != AccountKind::Microsoft {
        return Ok(None);
    }

    let now = Utc::now().timestamp();
    if account.expires_at.is_some_and(|exp| exp > now + 60) {
        return Ok(None);
    }

    let Some(ref refresh_tok) = account.refresh_token else {
        return Ok(None);
    };
    let Some(client_id) = resolve_client_id(account.ms_client_id.as_deref()) else {
        return Ok(None);
    };

    let resp = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id.as_str()),
            ("refresh_token", refresh_tok.as_str()),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|e| format!("Error renovando sesión Microsoft: {}", e))?;

    let status = resp.status();
    let raw_text = resp
        .text()
        .await
        .map_err(|e| format!("Error leyendo respuesta de renovación: {}", e))?;
    let token_body: MsTokenResponse = serde_json::from_str(&raw_text).map_err(|_| {
        format!(
            "Error renovando sesión Microsoft (HTTP {})",
            status.as_u16()
        )
    })?;

    let Some(access_token) = token_body.access_token else {
        let detail = token_body
            .error_description
            .or(token_body.error)
            .unwrap_or_else(|| "token expirado".to_string());
        return Err(format!(
            "La sesión de Microsoft caducó ({}). Vuelve a iniciar sesión en tu cuenta.",
            detail
        ));
    };

    let updated = exchange_msa_to_minecraft(
        client,
        &access_token,
        token_body.refresh_token.or_else(|| Some(refresh_tok.clone())),
        client_id,
    )
    .await?;

    Ok(Some(updated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_minecraft_standard() {
        let uuid = generate_offline_uuid("Notch");
        assert_eq!(uuid, "b50ad385-829d-3141-a216-7e7d7539ba7f");
    }

    #[test]
    fn validates_minecraft_nick_constraints() {
        assert!(create_offline_account("AmoraPlayer_1").is_ok());
        assert!(create_offline_account("ab").is_err());
        assert!(create_offline_account("Invalid Space").is_err());
    }

    #[test]
    fn formats_mojang_uuid_with_hyphens() {
        assert_eq!(
            format_hyphenated_uuid("069a79f444e94726a5befca90e38aaf5"),
            "069a79f4-44e9-4726-a5be-fca90e38aaf5"
        );
    }
}
