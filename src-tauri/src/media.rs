use crate::models::{BackupResult, ScreenshotEntry, WorldEntry};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine};
use chrono::{DateTime, Local};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn calc_dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() {
                    total += calc_dir_size_bytes(&p);
                } else {
                    total += meta.len();
                }
            }
        }
    }
    total
}

fn format_system_time(st: std::time::SystemTime) -> String {
    let dt: DateTime<Local> = st.into();
    dt.format("%d/%m/%Y %H:%M").to_string()
}

/// Lists all Minecraft worlds inside `instances/<profile_id>/saves/`.
pub fn list_worlds(data_dir: &Path, profile_id: &str) -> Vec<WorldEntry> {
    let instance_dir = data_dir.join("instances").join(profile_id);
    let saves_dir = instance_dir.join("saves");
    let backups_dir = instance_dir.join("backups");

    let Ok(entries) = std::fs::read_dir(&saves_dir) else {
        return Vec::new();
    };

    let existing_backups: Vec<String> = std::fs::read_dir(&backups_dir)
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();

    let mut worlds = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        // Only treat folders containing level.dat (or region/) as real Minecraft worlds
        if !path.join("level.dat").exists() && !path.join("region").exists() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        let size_bytes = calc_dir_size_bytes(&path);
        let size_mb = ((size_bytes as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let last_modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .map(format_system_time)
            .unwrap_or_else(|_| "Desconocido".to_string());

        let prefix = format!("{}_", sanitize_filename(&folder_name));
        let backup_count = existing_backups
            .iter()
            .filter(|name| name.starts_with(&prefix) && name.ends_with(".zip"))
            .count();

        worlds.push(WorldEntry {
            name: folder_name,
            size_mb,
            last_modified,
            backup_count,
        });
    }

    worlds.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    worlds
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn zip_dir_recursive(
    root: &Path,
    current: &Path,
    zip: &mut ZipWriter<File>,
    options: SimpleFileOptions,
) -> Result<(), String> {
    let entries = std::fs::read_dir(current)
        .map_err(|e| format!("Error leyendo carpeta {:?}: {}", current, e))?;

    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");

        if path.is_dir() {
            zip.add_directory(format!("{}/", rel), options)
                .map_err(|e| format!("Error añadiendo carpeta al ZIP: {}", e))?;
            zip_dir_recursive(root, &path, zip, options)?;
        } else {
            // Skip active session.lock if the world is currently open
            if path.file_name().and_then(|n| n.to_str()) == Some("session.lock") {
                continue;
            }
            zip.start_file(rel, options)
                .map_err(|e| format!("Error iniciando archivo en ZIP: {}", e))?;
            let mut f = File::open(&path)
                .map_err(|e| format!("Error abriendo {:?}: {}", path, e))?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = f.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                zip.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// Compresses `instances/<profile_id>/saves/<world_name>` into `instances/<profile_id>/backups/<world>_YYYYMMDD_HHMMSS.zip`.
pub fn create_world_backup(
    data_dir: &Path,
    profile_id: &str,
    world_name: &str,
) -> Result<BackupResult, String> {
    if world_name.contains("..") || world_name.contains('/') || world_name.contains('\\') {
        return Err("Nombre de mundo inválido.".to_string());
    }

    let instance_dir = data_dir.join("instances").join(profile_id);
    let world_dir = instance_dir.join("saves").join(world_name);
    if !world_dir.is_dir() {
        return Err(format!("El mundo '{}' no existe en esta instancia.", world_name));
    }

    let backups_dir = instance_dir.join("backups");
    std::fs::create_dir_all(&backups_dir)
        .map_err(|e| format!("No se pudo crear carpeta backups: {}", e))?;

    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let zip_name = format!("{}_{}.zip", sanitize_filename(world_name), stamp);
    let zip_path = backups_dir.join(&zip_name);

    let file = File::create(&zip_path)
        .map_err(|e| format!("No se pudo crear archivo ZIP {:?}: {}", zip_path, e))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip_dir_recursive(&world_dir, &world_dir, &mut zip, options)?;
    zip.finish()
        .map_err(|e| format!("Error finalizando backup ZIP: {}", e))?;

    let size_bytes = std::fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0);
    let size_mb = ((size_bytes as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0;

    Ok(BackupResult {
        file_name: zip_name,
        full_path: zip_path.to_string_lossy().to_string(),
        size_mb,
    })
}

/// Lists the most recent screenshots in `instances/<profile_id>/screenshots/` with bounded pagination
/// to prevent large RAM spikes when an instance has dozens of high-res PNG captures.
pub fn list_screenshots(data_dir: &Path, profile_id: &str, limit: usize) -> Vec<ScreenshotEntry> {
    let Ok(safe_id) = crate::security::validate_safe_id(profile_id) else {
        return Vec::new();
    };
    let dir = data_dir
        .join("instances")
        .join(safe_id)
        .join("screenshots");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut files: Vec<(std::time::SystemTime, PathBuf, u64)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        if ext != "png" && ext != "jpg" && ext != "jpeg" {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            files.push((modified, path, meta.len()));
        }
    }

    files.sort_by(|a, b| b.0.cmp(&a.0));
    let cap = limit.clamp(1, 48);

    let mut result = Vec::with_capacity(cap.min(files.len()));
    for (modified, path, size_bytes) in files.into_iter().take(cap) {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let mime = if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            "image/png"
        } else {
            "image/jpeg"
        };
        let data_url = format!("data:{};base64,{}", mime, BASE64_STD.encode(&bytes));
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();

        result.push(ScreenshotEntry {
            file_name,
            full_path: path.to_string_lossy().to_string(),
            size_kb: (size_bytes / 1024).max(1),
            taken_at: format_system_time(modified),
            data_url,
        });
    }

    result
}

/// Opens an instance subfolder (`saves`, `backups`, `screenshots`, `mods`, `shaderpacks`) in the OS file manager.
pub fn open_instance_folder(
    data_dir: &Path,
    profile_id: &str,
    subfolder: Option<&str>,
) -> Result<(), String> {
    let safe_id = crate::security::validate_safe_id(profile_id)?;
    let mut target = data_dir.join("instances").join(safe_id);
    if let Some(sub) = subfolder.filter(|s| !s.trim().is_empty()) {
        if sub.contains("..") || sub.contains('/') || sub.contains('\\') {
            return Err("Subcarpeta inválida.".to_string());
        }
        target = target.join(sub);
    }
    std::fs::create_dir_all(&target)
        .map_err(|e| format!("No se pudo crear carpeta {:?}: {}", target, e))?;

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("No se pudo abrir Explorer: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("No se pudo abrir Finder: {}", e))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("No se pudo abrir el gestor de archivos: {}", e))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_valid_zip_backup_of_world_folder() {
        let tmp = std::env::temp_dir().join(format!("amora_test_backup_{}", std::process::id()));
        let world_dir = tmp.join("instances/test-prof/saves/MiMundo");
        std::fs::create_dir_all(&world_dir).unwrap();
        std::fs::write(world_dir.join("level.dat"), b"fake-nbt-world-data").unwrap();
        std::fs::write(world_dir.join("session.lock"), b"locked").unwrap();

        let worlds = list_worlds(&tmp, "test-prof");
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].name, "MiMundo");

        let backup = create_world_backup(&tmp, "test-prof", "MiMundo").unwrap();
        assert!(backup.file_name.starts_with("MiMundo_"));
        assert!(backup.file_name.ends_with(".zip"));
        assert!(Path::new(&backup.full_path).exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
