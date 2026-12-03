use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rand::rngs::OsRng;
use rsa::{
    pkcs1v15::SigningKey,
    pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, LineEnding},
    signature::{SignatureEncoding, Signer},
    RsaPrivateKey,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha1::Sha1;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSkinSummary {
    pub has_skin: bool,
    pub has_cape: bool,
    pub skin_model: String,
    pub skin_data_url: Option<String>,
    pub cape_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct LocalSkinMeta {
    skin_model: String,
}

fn skins_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skins")
}

fn read_meta(data_dir: &Path) -> LocalSkinMeta {
    let path = skins_dir(data_dir).join("meta.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<LocalSkinMeta>(&s).ok())
        .map(|mut m| {
            if m.skin_model != "slim" {
                m.skin_model = "classic".to_string();
            }
            m
        })
        .unwrap_or_else(|| LocalSkinMeta {
            skin_model: "classic".to_string(),
        })
}

fn write_meta(data_dir: &Path, model: &str) -> Result<(), String> {
    let dir = skins_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let clean = if model == "slim" { "slim" } else { "classic" };
    let raw = serde_json::to_string_pretty(&LocalSkinMeta {
        skin_model: clean.to_string(),
    })
    .map_err(|e| e.to_string())?;
    std::fs::write(dir.join("meta.json"), raw).map_err(|e| e.to_string())
}

/// Validates PNG signature, max size (256 KB), and IHDR dimensions without extra image crates.
pub fn validate_png_bytes(bytes: &[u8], kind: &str) -> Result<(u32, u32), String> {
    if bytes.len() < 24 || bytes.len() > 256 * 1024 {
        return Err("El archivo PNG debe pesar entre 24 bytes y 256 KB.".into());
    }
    if &bytes[0..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return Err("El archivo no es una imagen PNG válida.".into());
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);

    let ok = match kind {
        "skin" => (w == 64 && (h == 64 || h == 32)) || (w == 128 && h == 128),
        "cape" => (w == 64 && h == 32) || (w == 128 && h == 64) || (w == 22 && h == 17),
        _ => false,
    };

    if !ok {
        return Err(format!(
            "Dimensiones inválidas ({w}x{h}). Skins: 64x64 / 64x32 / 128x128; Capas: 64x32 / 128x64."
        ));
    }
    Ok((w, h))
}

pub fn get_local_skin_summary(data_dir: &Path) -> LocalSkinSummary {
    let dir = skins_dir(data_dir);
    let meta = read_meta(data_dir);
    let skin_bytes = std::fs::read(dir.join("skin.png")).ok();
    let cape_bytes = std::fs::read(dir.join("cape.png")).ok();

    LocalSkinSummary {
        has_skin: skin_bytes.is_some(),
        has_cape: cape_bytes.is_some(),
        skin_model: meta.skin_model,
        skin_data_url: skin_bytes.map(|b| format!("data:image/png;base64,{}", B64.encode(b))),
        cape_data_url: cape_bytes.map(|b| format!("data:image/png;base64,{}", B64.encode(b))),
    }
}

pub fn has_custom_local_textures(data_dir: &Path) -> bool {
    let dir = skins_dir(data_dir);
    dir.join("skin.png").exists() || dir.join("cape.png").exists()
}

pub fn save_local_texture(
    data_dir: &Path,
    kind: &str,
    png_base64: &str,
    model: Option<&str>,
) -> Result<LocalSkinSummary, String> {
    if kind != "skin" && kind != "cape" {
        return Err("Tipo de textura inválido.".into());
    }
    let cleaned = png_base64
        .trim()
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(png_base64.trim());
    let bytes = B64
        .decode(cleaned)
        .map_err(|_| "No se pudo decodificar la imagen PNG.".to_string())?;
    validate_png_bytes(&bytes, kind)?;

    let dir = skins_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file_name = if kind == "skin" { "skin.png" } else { "cape.png" };
    std::fs::write(dir.join(file_name), &bytes)
        .map_err(|e| format!("No se pudo guardar {file_name}: {e}"))?;

    if let Some(m) = model {
        write_meta(data_dir, m)?;
    }

    Ok(get_local_skin_summary(data_dir))
}

pub fn set_local_skin_model(data_dir: &Path, model: &str) -> Result<LocalSkinSummary, String> {
    write_meta(data_dir, model)?;
    Ok(get_local_skin_summary(data_dir))
}

pub fn clear_local_texture(data_dir: &Path, kind: &str) -> Result<LocalSkinSummary, String> {
    let file_name = match kind {
        "skin" => "skin.png",
        "cape" => "cape.png",
        _ => return Err("Tipo de textura inválido.".into()),
    };
    let path = skins_dir(data_dir).join(file_name);
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(get_local_skin_summary(data_dir))
}

#[derive(Deserialize)]
struct MojangProfileId {
    id: String,
}

#[derive(Deserialize)]
struct MojangSessionProfile {
    properties: Vec<MojangProp>,
}

#[derive(Deserialize)]
struct MojangProp {
    name: String,
    value: String,
}

/// Imports a Minecraft Java player's real PNG skin (and detects Steve/Alex model) in 1 click.
pub async fn import_skin_from_username(
    client: &reqwest::Client,
    data_dir: &Path,
    username: &str,
) -> Result<LocalSkinSummary, String> {
    let clean = username.trim();
    if clean.len() < 3
        || clean.len() > 16
        || !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("Introduce un nombre de jugador de Minecraft válido (3–16 caracteres).".into());
    }

    let mut skin_url: Option<String> = None;
    let mut detected_model = "classic".to_string();

    // Try official Mojang API first to get exact skin URL and Steve/Alex model
    if let Ok(resp) = client
        .get(format!("https://api.mojang.com/users/profiles/minecraft/{clean}"))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(prof) = resp.json::<MojangProfileId>().await {
                if let Ok(sess) = client
                    .get(format!(
                        "https://sessionserver.mojang.com/session/minecraft/profile/{}",
                        prof.id
                    ))
                    .send()
                    .await
                {
                    if let Ok(sp) = sess.json::<MojangSessionProfile>().await {
                        if let Some(tex_prop) = sp.properties.iter().find(|p| p.name == "textures") {
                            if let Ok(decoded) = B64.decode(&tex_prop.value) {
                                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&decoded) {
                                    if let Some(url) = v["textures"]["SKIN"]["url"].as_str() {
                                        skin_url = Some(url.replace("http://", "https://"));
                                    }
                                    if v["textures"]["SKIN"]["metadata"]["model"].as_str() == Some("slim") {
                                        detected_model = "slim".to_string();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let download_url = skin_url.unwrap_or_else(|| format!("https://mc-heads.net/download/{clean}"));
    let resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| format!("Error descargando skin de '{clean}': {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("No se encontró una skin pública para el jugador '{clean}'."));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Error leyendo imagen de skin: {e}"))?;

    validate_png_bytes(&bytes, "skin")?;
    let dir = skins_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("skin.png"), &bytes)
        .map_err(|e| format!("No se pudo guardar skin.png: {e}"))?;
    write_meta(data_dir, &detected_model)?;

    Ok(get_local_skin_summary(data_dir))
}

/// Resolves NameMC page links (e.g. `https://es.namemc.com/cape/e22327fef7324090` or `/skin/<id>`)
/// into their direct PNG CDN URL `https://s.namemc.com/i/<id>.png`, or keeps any direct HTTPS URL.
pub fn resolve_texture_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with("https://") {
        return Err("La URL debe empezar por https:// (ej. https://es.namemc.com/cape/...).".into());
    }
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed).trim_end_matches('/');

    // Match https://<lang>.namemc.com/(cape|skin|texture)/<hex_id>
    if let Some(after_scheme) = without_query.strip_prefix("https://") {
        let mut parts = after_scheme.split('/');
        let host = parts.next().unwrap_or("");
        if host == "namemc.com" || host.ends_with(".namemc.com") {
            if host == "s.namemc.com" {
                return Ok(without_query.to_string());
            }
            let kind_seg = parts.next().unwrap_or("");
            let id_seg = parts.next().unwrap_or("").trim_end_matches(".png");
            if matches!(kind_seg, "cape" | "skin" | "texture")
                && !id_seg.is_empty()
                && id_seg.chars().all(|c| c.is_ascii_hexdigit())
            {
                return Ok(format!("https://s.namemc.com/i/{id_seg}.png"));
            }
        }
    }

    Ok(trimmed.to_string())
}

/// Downloads a skin PNG from a NameMC skin link or direct HTTPS PNG URL.
pub async fn import_skin_from_url(
    client: &reqwest::Client,
    data_dir: &Path,
    url: &str,
) -> Result<LocalSkinSummary, String> {
    let direct_url = resolve_texture_url(url)?;
    let resp = client
        .get(&direct_url)
        .send()
        .await
        .map_err(|e| format!("Error descargando skin desde URL: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("No se pudo descargar la skin (HTTP {}).", resp.status()));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Error leyendo skin PNG: {e}"))?;

    validate_png_bytes(&bytes, "skin")?;
    let dir = skins_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("skin.png"), &bytes)
        .map_err(|e| format!("No se pudo guardar skin.png: {e}"))?;

    Ok(get_local_skin_summary(data_dir))
}

/// Downloads a cape PNG from a NameMC cape link (`https://es.namemc.com/cape/...`),
/// `textures.minecraft.net`, or any direct HTTPS PNG URL.
pub async fn import_cape_from_url(
    client: &reqwest::Client,
    data_dir: &Path,
    url: &str,
) -> Result<LocalSkinSummary, String> {
    let direct_url = resolve_texture_url(url)?;
    let resp = client
        .get(&direct_url)
        .send()
        .await
        .map_err(|e| format!("Error descargando capa: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "No se pudo descargar la capa desde {direct_url} (HTTP {}).",
            resp.status()
        ));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Error leyendo capa PNG: {e}"))?;

    validate_png_bytes(&bytes, "cape")?;
    let dir = skins_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("cape.png"), &bytes)
        .map_err(|e| format!("No se pudo guardar cape.png: {e}"))?;

    Ok(get_local_skin_summary(data_dir))
}

// ---------------------------------------------------------------------------
// Ultra-lightweight embedded Yggdrasil micro-server on 127.0.0.1 (zero Axum!)
// ---------------------------------------------------------------------------

struct LocalYggState {
    data_dir: PathBuf,
    port: u16,
    username: String,
    uuid_nodash: String,
    private_key: RsaPrivateKey,
    public_pem: String,
}

static EMBEDDED_SERVER: OnceLock<Arc<Mutex<LocalYggState>>> = OnceLock::new();

fn load_or_create_local_rsa(data_dir: &Path) -> Result<(RsaPrivateKey, String), String> {
    let dir = skins_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let pem_path = dir.join("local_yggdrasil.pem");

    let key = if pem_path.exists() {
        let pem = std::fs::read_to_string(&pem_path).map_err(|e| e.to_string())?;
        RsaPrivateKey::from_pkcs8_pem(&pem).map_err(|e| e.to_string())?
    } else {
        let generated = RsaPrivateKey::new(&mut OsRng, 2048)
            .map_err(|e| format!("Error generando clave RSA local: {e}"))?;
        let pem = generated
            .to_pkcs8_pem(LineEnding::LF)
            .map_err(|e| e.to_string())?;
        let _ = std::fs::write(&pem_path, pem.as_bytes());
        generated
    };

    let public_pem = key
        .to_public_key()
        .to_public_key_pem(LineEnding::LF)
        .map_err(|e| e.to_string())?;
    Ok((key, public_pem))
}

/// Ensures the invisible local Yggdrasil micro-server is running on `127.0.0.1:<free_port>`
/// and updated with the current player's `username` and `uuid`.
pub async fn ensure_local_yggdrasil_url(
    data_dir: &Path,
    username: &str,
    uuid: &str,
) -> Result<String, String> {
    let clean_uuid = uuid.replace('-', "");

    if let Some(shared) = EMBEDDED_SERVER.get() {
        let mut guard = shared.lock().map_err(|_| "Lock error".to_string())?;
        guard.username = username.to_string();
        guard.uuid_nodash = clean_uuid;
        return Ok(format!("http://127.0.0.1:{}", guard.port));
    }

    let dir_clone = data_dir.to_path_buf();
    let (private_key, public_pem) = tokio::task::spawn_blocking(move || load_or_create_local_rsa(&dir_clone))
        .await
        .map_err(|e| e.to_string())??;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("No se pudo iniciar micro-servidor de skins local: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();

    let state = Arc::new(Mutex::new(LocalYggState {
        data_dir: data_dir.to_path_buf(),
        port,
        username: username.to_string(),
        uuid_nodash: clean_uuid,
        private_key,
        public_pem,
    }));

    let _ = EMBEDDED_SERVER.set(Arc::clone(&state));

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                continue;
            };
            let st = Arc::clone(&state);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let first_line = req_str.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let raw_path = parts.next().unwrap_or("/");
                let path = raw_path.split('?').next().unwrap_or("/");

                let (status, content_type, body) = handle_ygg_request(&st, method, path);
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                if !body.is_empty() {
                    let _ = stream.write_all(&body).await;
                }
            });
        }
    });

    Ok(format!("http://127.0.0.1:{port}"))
}

fn handle_ygg_request(
    shared: &Arc<Mutex<LocalYggState>>,
    method: &str,
    path: &str,
) -> (&'static str, &'static str, Vec<u8>) {
    let Ok(st) = shared.lock() else {
        return ("500 Internal Server Error", "text/plain", vec![]);
    };

    if path == "/" || path.is_empty() {
        let meta = json!({
            "meta": {
                "serverName": "AmoraLauncher Local Skins",
                "implementationName": "AmoraLauncher",
                "implementationVersion": env!("CARGO_PKG_VERSION")
            },
            "skinDomains": ["127.0.0.1", "localhost"],
            "signaturePublickey": st.public_pem
        });
        return ("200 OK", "application/json", meta.to_string().into_bytes());
    }

    if path == "/textures/skin.png" {
        if let Ok(bytes) = std::fs::read(skins_dir(&st.data_dir).join("skin.png")) {
            return ("200 OK", "image/png", bytes);
        }
        return ("404 Not Found", "text/plain", vec![]);
    }

    if path == "/textures/cape.png" {
        if let Ok(bytes) = std::fs::read(skins_dir(&st.data_dir).join("cape.png")) {
            return ("200 OK", "image/png", bytes);
        }
        return ("404 Not Found", "text/plain", vec![]);
    }

    if path.starts_with("/sessionserver/session/minecraft/profile/") {
        let mut textures = serde_json::Map::new();
        let dir = skins_dir(&st.data_dir);
        let meta = read_meta(&st.data_dir);

        if dir.join("skin.png").exists() {
            let mut skin_obj = serde_json::Map::new();
            skin_obj.insert(
                "url".into(),
                json!(format!("http://127.0.0.1:{}/textures/skin.png", st.port)),
            );
            if meta.skin_model == "slim" {
                skin_obj.insert("metadata".into(), json!({ "model": "slim" }));
            }
            textures.insert("SKIN".into(), serde_json::Value::Object(skin_obj));
        }

        if dir.join("cape.png").exists() {
            textures.insert(
                "CAPE".into(),
                json!({ "url": format!("http://127.0.0.1:{}/textures/cape.png", st.port) }),
            );
        }

        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let payload = json!({
            "timestamp": ts,
            "profileId": st.uuid_nodash,
            "profileName": st.username,
            "textures": textures
        });
        let encoded = B64.encode(payload.to_string().as_bytes());
        let signing_key = SigningKey::<Sha1>::new(st.private_key.clone());
        let sig = B64.encode(signing_key.sign(encoded.as_bytes()).to_bytes());

        let profile = json!({
            "id": st.uuid_nodash,
            "name": st.username,
            "properties": [{
                "name": "textures",
                "value": encoded,
                "signature": sig
            }]
        });
        return ("200 OK", "application/json", profile.to_string().into_bytes());
    }

    if method == "POST" && path == "/api/profiles/minecraft" {
        let arr = json!([{ "id": st.uuid_nodash, "name": st.username }]);
        return ("200 OK", "application/json", arr.to_string().into_bytes());
    }

    if method == "POST" && path.ends_with("/join") {
        return ("204 No Content", "application/json", vec![]);
    }

    ("404 Not Found", "text/plain", vec![])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_64x64_png_header_and_rejects_bad_dimensions() {
        let mut fake_png = Vec::new();
        fake_png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        fake_png.extend_from_slice(&13u32.to_be_bytes());
        fake_png.extend_from_slice(b"IHDR");
        fake_png.extend_from_slice(&64u32.to_be_bytes());
        fake_png.extend_from_slice(&64u32.to_be_bytes());
        fake_png.extend_from_slice(&[8, 6, 0, 0, 0]);

        assert_eq!(validate_png_bytes(&fake_png, "skin"), Ok((64, 64)));
        assert!(validate_png_bytes(&fake_png, "cape").is_err());
        assert!(validate_png_bytes(b"not-a-png", "skin").is_err());
    }

    #[test]
    fn resolves_namemc_cape_and_skin_urls() {
        assert_eq!(
            resolve_texture_url("https://es.namemc.com/cape/e22327fef7324090").unwrap(),
            "https://s.namemc.com/i/e22327fef7324090.png"
        );
        assert_eq!(
            resolve_texture_url("https://namemc.com/skin/e0a8bfb223df25c8").unwrap(),
            "https://s.namemc.com/i/e0a8bfb223df25c8.png"
        );
        assert_eq!(
            resolve_texture_url("https://s.namemc.com/i/e22327fef7324090.png").unwrap(),
            "https://s.namemc.com/i/e22327fef7324090.png"
        );
    }
}
