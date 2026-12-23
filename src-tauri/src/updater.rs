use crate::models::{LaunchProgressEvent, UpdateInfo};
use futures_util::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/CosminSrd/AmoraLauncher/releases/latest";

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

/// Removes any leftover updater artifacts created during a previous in-place self-update.
pub fn cleanup_old_executable() {
    if let Ok(exe) = std::env::current_exe() {
        for ext in ["old.exe", "new.exe", "write_check.tmp"] {
            let leftover = exe.with_extension(ext);
            if leftover.exists() {
                let _ = std::fs::remove_file(leftover);
            }
        }
    }
}

fn parse_semver(ver: &str) -> ((u32, u32, u32), bool) {
    let trimmed = ver.trim().trim_start_matches('v').trim_start_matches('V');
    let mut parts = trimmed.splitn(2, '-');
    let core = parts.next().unwrap_or(trimmed);
    let is_stable = parts.next().is_none();
    let mut nums = core.split('.').map(|s| s.parse::<u32>().unwrap_or(0));
    (
        (
            nums.next().unwrap_or(0),
            nums.next().unwrap_or(0),
            nums.next().unwrap_or(0),
        ),
        is_stable,
    )
}

/// Compares semantic versions (`remote > current`), treating stable releases as newer than pre-releases of the same tuple.
pub fn is_newer_version(current: &str, remote: &str) -> bool {
    parse_semver(remote) > parse_semver(current)
}

fn extract_sha256(digest_field: Option<&str>) -> Option<String> {
    let raw = digest_field?.trim();
    let hex = raw.strip_prefix("sha256:")?;
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

pub async fn check_github_update(client: &reqwest::Client) -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();

    let resp = client
        .get(GITHUB_LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("No se pudo consultar GitHub Releases: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Ok(UpdateInfo {
            current_version: current.clone(),
            latest_version: current,
            update_available: false,
            release_notes: String::new(),
            release_url: "https://github.com/CosminSrd/AmoraLauncher/releases".to_string(),
            portable_url: None,
            portable_sha256: None,
            setup_url: None,
            setup_sha256: None,
        });
    }

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub API devolvió estado HTTP {}",
            resp.status()
        ));
    }

    let release: GhRelease = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida de GitHub Releases: {}", e))?;

    let latest_clean = release
        .tag_name
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_string();
    let update_available = is_newer_version(&current, &latest_clean);

    let portable = release
        .assets
        .iter()
        .find(|a| a.name.to_lowercase().contains("portable") && a.name.ends_with(".exe"));
    let setup = release
        .assets
        .iter()
        .find(|a| a.name.to_lowercase().contains("setup") && a.name.ends_with(".exe"));

    Ok(UpdateInfo {
        current_version: current,
        latest_version: latest_clean,
        update_available,
        release_notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        portable_url: portable.map(|a| a.browser_download_url.clone()),
        portable_sha256: portable.and_then(|a| extract_sha256(a.digest.as_deref())),
        setup_url: setup.map(|a| a.browser_download_url.clone()),
        setup_sha256: setup.and_then(|a| extract_sha256(a.digest.as_deref())),
    })
}

fn emit_update_progress(app: &AppHandle, stage: impl Into<String>, percent: u8, active: bool) {
    let _ = app.emit(
        "amora://update-progress",
        LaunchProgressEvent {
            stage: stage.into(),
            percent,
            active,
        },
    );
}

async fn download_verified_binary(
    app: &AppHandle,
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha256: Option<&str>,
) -> Result<(), String> {
    let Some(expected) = expected_sha256.filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())) else {
        return Err(
            "La release no incluye un digest SHA-256 válido; por seguridad se canceló la auto-actualización."
                .to_string(),
        );
    };

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Error descargando actualización: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {} descargando actualización", resp.status()));
    }

    let total_bytes = resp.content_length().unwrap_or(8_500_000).max(1);
    let mut downloaded: u64 = 0;

    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("No se pudo escribir archivo temporal {:?}: {}", dest, e))?;

    let mut hasher = Sha256::new();
    let mut stream = resp.bytes_stream();
    let mut last_pct = 0u8;

    let stream_res: Result<(), String> = async {
        while let Some(chunk_res) = stream.next().await {
            let chunk = chunk_res.map_err(|e| format!("Corte de red en actualización: {}", e))?;
            hasher.update(&chunk);
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("Error guardando actualización: {}", e))?;
            downloaded += chunk.len() as u64;
            let pct = (10 + (downloaded * 80 / total_bytes)).min(92) as u8;
            if pct >= last_pct + 4 {
                last_pct = pct;
                emit_update_progress(
                    app,
                    format!("Descargando actualización ({}%)...", pct),
                    pct,
                    true,
                );
            }
        }
        file.flush()
            .await
            .map_err(|e| format!("Error cerrando buffer de actualización: {}", e))?;
        Ok(())
    }
    .await;

    drop(file);
    if let Err(err) = stream_res {
        let _ = tokio::fs::remove_file(dest).await;
        return Err(err);
    }

    emit_update_progress(app, "Verificando firma SHA-256...", 95, true);
    let actual = format!("{:x}", hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected) {
        let _ = tokio::fs::remove_file(dest).await;
        return Err(format!(
            "Verificación SHA-256 fallida (esperado {}, recibido {})",
            expected, actual
        ));
    }

    Ok(())
}

fn can_write_alongside(exe_path: &Path) -> bool {
    let probe = exe_path.with_extension("write_check.tmp");
    match std::fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Downloads the latest release binary, verifies its SHA-256 digest, swaps the executable in-place
/// (or runs the NSIS setup updater if installed in a protected folder), and restarts AmoraLauncher.
pub async fn apply_self_update(
    app: AppHandle,
    client: reqwest::Client,
    info: UpdateInfo,
) -> Result<(), String> {
    if !cfg!(target_os = "windows") {
        return Err(format!(
            "Auto-instalación directa activa en Windows (.exe). Descarga la nueva versión en: {}",
            info.release_url
        ));
    }

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("No se pudo ubicar el ejecutable actual: {}", e))?;

    emit_update_progress(
        &app,
        format!("Iniciando descarga de v{}...", info.latest_version),
        8,
        true,
    );

    // Strategy A: Fast zero-popup atomic swap when current directory is writable (Portable & %LOCALAPPDATA% NSIS)
    if can_write_alongside(&current_exe) {
        if let Some(ref portable_url) = info.portable_url {
            let staged_new = current_exe.with_extension("new.exe");
            let backup_old = current_exe.with_extension("old.exe");

            download_verified_binary(
                &app,
                &client,
                portable_url,
                &staged_new,
                info.portable_sha256.as_deref(),
            )
            .await?;

            emit_update_progress(&app, "Aplicando actualización y reiniciando...", 98, true);

            let _ = std::fs::remove_file(&backup_old);
            std::fs::rename(&current_exe, &backup_old).map_err(|e| {
                let _ = std::fs::remove_file(&staged_new);
                format!("No se pudo renombrar el ejecutable en uso: {}", e)
            })?;

            if let Err(e) = std::fs::rename(&staged_new, &current_exe) {
                let _ = std::fs::rename(&backup_old, &current_exe);
                return Err(format!("Error activando el nuevo ejecutable: {}", e));
            }

            if let Err(e) = Command::new(&current_exe).spawn() {
                return Err(format!(
                    "Actualización aplicada, pero no se pudo reiniciar automáticamente: {}",
                    e
                ));
            }
            app.exit(0);
            return Ok(());
        }
    }

    // Strategy B: Protected directory (e.g. C:\Program Files) -> download and run Setup installer
    if let Some(ref setup_url) = info.setup_url {
        let temp_setup = std::env::temp_dir().join(format!(
            "AmoraLauncher-Update-{}-{}.exe",
            info.latest_version,
            std::process::id()
        ));

        download_verified_binary(
            &app,
            &client,
            setup_url,
            &temp_setup,
            info.setup_sha256.as_deref(),
        )
        .await?;

        emit_update_progress(&app, "Abriendo instalador de actualización...", 99, true);
        Command::new(&temp_setup)
            .spawn()
            .map_err(|e| format!("No se pudo lanzar el instalador de actualización: {}", e))?;
        app.exit(0);
        return Ok(());
    }

    emit_update_progress(&app, "Error", 0, false);
    Err("La release no contiene ejecutables .exe compatibles.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semantic_versions_correctly() {
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.1.1", "0.2.0"));
        assert!(is_newer_version("0.9.9", "v1.0.0"));
        assert!(!is_newer_version("0.1.1", "v0.1.1"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
    }
}
