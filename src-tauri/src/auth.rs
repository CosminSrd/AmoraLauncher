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
        yggdrasil_url: None,
        client_token: None,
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
    if clean.len() == 32 {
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
    let uhs = xbl
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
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
            Some(2148916233) => "Esta cuenta Microsoft no tiene un perfil de Xbox creado. Entra una vez en xbox.com para crearlo.",
            Some(2148916235) => "Xbox Live no está disponible en tu país o región.",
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
        yggdrasil_url: None,
        client_token: None,
    })
}

/// Polls Microsoft OAuth token endpoint until the user finishes signing in on microsoft.com/link.
pub async fn complete_microsoft_device_login(
    client: &reqwest::Client,
    client_id: &str,
    device_code: &str,
    interval_secs: u64,
) -> Result<Account, String> {
    let wait_secs = interval_secs.clamp(3, 10);

    // Poll up to ~3 minutes
    for _ in 0..36 {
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

        let token_body: MsTokenResponse = resp
            .json()
            .await
            .map_err(|e| format!("Respuesta token Microsoft inválida: {}", e))?;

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
            Some("authorization_pending") => {
                tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
            }
            Some("slow_down") => {
                tokio::time::sleep(std::time::Duration::from_secs(wait_secs + 3)).await;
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
            None => {
                tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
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

    let token_body: MsTokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta de renovación inválida: {}", e))?;

    let Some(access_token) = token_body.access_token else {
        return Err("La sesión de Microsoft caducó. Vuelve a iniciar sesión en tu cuenta.".to_string());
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

/// Normalizes a user-provided AmoraSkins / Yggdrasil URL (e.g. `http://127.0.0.1:8090` -> `http://127.0.0.1:8090/api/yggdrasil`).
pub fn normalize_yggdrasil_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Introduce la URL de tu servidor AmoraSkins (ej. http://127.0.0.1:8090).".into());
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("localhost") || trimmed.starts_with("127.") || trimmed.starts_with("192.168.") {
        format!("http://{trimmed}")
    } else {
        format!("https://{trimmed}")
    };

    if with_scheme.ends_with("/api/yggdrasil") {
        Ok(with_scheme)
    } else {
        Ok(format!("{with_scheme}/api/yggdrasil"))
    }
}

fn build_yggdrasil_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("CosminSrd/AmoraLauncher/0.2.4")
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Error creando cliente HTTP Yggdrasil: {e}"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct YggdrasilProfile {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct YggdrasilAuthResp {
    access_token: String,
    client_token: String,
    selected_profile: Option<YggdrasilProfile>,
    available_profiles: Option<Vec<YggdrasilProfile>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct YggdrasilErrorResp {
    error_message: Option<String>,
}

/// Authenticates against an AmoraSkins or Yggdrasil (`authlib-injector`) server.
pub async fn login_yggdrasil_account(
    server_url: &str,
    username: &str,
    password: &str,
) -> Result<Account, String> {
    let api_url = normalize_yggdrasil_url(server_url)?;
    let uname = username.trim();
    if uname.is_empty() || password.is_empty() {
        return Err("Introduce tu usuario y contraseña de AmoraSkins.".into());
    }

    let client = build_yggdrasil_http_client()?;
    let resp = client
        .post(format!("{api_url}/authserver/authenticate"))
        .json(&json!({
            "agent": { "name": "Minecraft", "version": 1 },
            "username": uname,
            "password": password,
            "requestUser": true
        }))
        .send()
        .await
        .map_err(|e| format!("No se pudo conectar con AmoraSkins ({api_url}): {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err_msg = resp
            .json::<YggdrasilErrorResp>()
            .await
            .ok()
            .and_then(|e| e.error_message)
            .unwrap_or_else(|| format!("Error HTTP {status}"));
        return Err(format!("AmoraSkins rechazó el acceso: {err_msg}"));
    }

    let parsed: YggdrasilAuthResp = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida del servidor AmoraSkins: {e}"))?;

    let profile = parsed
        .selected_profile
        .or_else(|| parsed.available_profiles.and_then(|mut v| v.pop()))
        .ok_or_else(|| "La cuenta no tiene ningún perfil de jugador seleccionado.".to_string())?;

    let uuid = format_hyphenated_uuid(&profile.id);
    Ok(Account {
        id: format!("yggdrasil-{}", uuid),
        username: profile.name,
        uuid,
        kind: AccountKind::Yggdrasil,
        access_token: Some(parsed.access_token),
        refresh_token: None,
        expires_at: None,
        ms_client_id: None,
        yggdrasil_url: Some(api_url),
        client_token: Some(parsed.client_token),
    })
}

/// Validates and silently refreshes an AmoraSkins / Yggdrasil access token before launching.
pub async fn refresh_yggdrasil_account_if_needed(account: &Account) -> Result<Option<Account>, String> {
    if account.kind != AccountKind::Yggdrasil {
        return Ok(None);
    }
    let (Some(api_url), Some(access_token)) = (&account.yggdrasil_url, &account.access_token) else {
        return Ok(None);
    };

    let client = build_yggdrasil_http_client()?;
    let val_resp = client
        .post(format!("{api_url}/authserver/validate"))
        .json(&json!({
            "accessToken": access_token,
            "clientToken": account.client_token
        }))
        .send()
        .await;

    if let Ok(r) = val_resp {
        if r.status().as_u16() == 204 {
            return Ok(None);
        }
    }

    let ref_resp = client
        .post(format!("{api_url}/authserver/refresh"))
        .json(&json!({
            "accessToken": access_token,
            "clientToken": account.client_token
        }))
        .send()
        .await
        .map_err(|e| format!("Error renovando sesión AmoraSkins: {e}"))?;

    if !ref_resp.status().is_success() {
        return Ok(None);
    }

    let refreshed: YggdrasilAuthResp = ref_resp
        .json()
        .await
        .map_err(|e| format!("Respuesta de renovación AmoraSkins inválida: {e}"))?;

    let mut updated = account.clone();
    updated.access_token = Some(refreshed.access_token);
    updated.client_token = Some(refreshed.client_token);
    if let Some(p) = refreshed.selected_profile {
        updated.username = p.name;
        updated.uuid = format_hyphenated_uuid(&p.id);
    }
    Ok(Some(updated))
}

#[derive(Deserialize)]
struct AuthlibArtifactMeta {
    download_url: String,
    checksums: Option<AuthlibChecksums>,
}

#[derive(Deserialize)]
struct AuthlibChecksums {
    sha256: Option<String>,
}

/// Downloads and caches `authlib-injector.jar` (verified by SHA-256) so AmoraSkins works in 1 click.
pub async fn ensure_authlib_injector(
    http: &reqwest::Client,
    data_dir: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    let dest = data_dir.join("libraries").join("authlib-injector.jar");
    if dest.exists() && std::fs::metadata(&dest).map(|m| m.len() > 100_000).unwrap_or(false) {
        return Ok(dest);
    }

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let meta: AuthlibArtifactMeta = http
        .get("https://authlib-injector.yushi.moe/artifact/latest.json")
        .send()
        .await
        .map_err(|e| format!("No se pudo consultar authlib-injector: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Metadatos de authlib-injector inválidos: {e}"))?;

    let bytes = http
        .get(&meta.download_url)
        .send()
        .await
        .map_err(|e| format!("Error descargando authlib-injector.jar: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Error leyendo authlib-injector.jar: {e}"))?;

    if let Some(expected_sha) = meta.checksums.and_then(|c| c.sha256) {
        use sha2::Digest as Sha2Digest;
        let actual = format!("{:x}", sha2::Sha256::digest(&bytes));
        if !actual.eq_ignore_ascii_case(&expected_sha) {
            return Err("SHA-256 de authlib-injector.jar no coincide.".into());
        }
    }

    std::fs::write(&dest, &bytes)
        .map_err(|e| format!("No se pudo guardar authlib-injector.jar: {e}"))?;
    Ok(dest)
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

    #[test]
    fn normalizes_amoraskins_yggdrasil_urls() {
        assert_eq!(
            normalize_yggdrasil_url("http://127.0.0.1:8090/").unwrap(),
            "http://127.0.0.1:8090/api/yggdrasil"
        );
        assert_eq!(
            normalize_yggdrasil_url("https://skins.amora.gg/api/yggdrasil/").unwrap(),
            "https://skins.amora.gg/api/yggdrasil"
        );
        assert_eq!(
            normalize_yggdrasil_url("localhost:8090").unwrap(),
            "http://localhost:8090/api/yggdrasil"
        );
    }
}
