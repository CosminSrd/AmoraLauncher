use crate::models::{LauncherProfile, Modloader, OptimizationPreset};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Deserialize)]
struct MrpackIndex {
    name: Option<String>,
    dependencies: std::collections::HashMap<String, String>,
    files: Vec<MrpackFile>,
}

#[derive(Deserialize)]
struct MrpackFile {
    path: String,
    downloads: Vec<String>,
    env: Option<MrpackEnv>,
}

#[derive(Deserialize)]
struct MrpackEnv {
    client: Option<String>,
}

fn sanitize_rel_path(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return None;
    }
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            std::path::Component::Normal(s) => clean.push(s),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

/// Imports a Modrinth `.mrpack` archive (received as Base64 from the UI), creating a new instance
/// with its overrides and downloading all client-side mod/shader/resourcepack files.
pub async fn import_mrpack_archive(
    http: &reqwest::Client,
    data_dir: &Path,
    mrpack_base64: &str,
) -> Result<LauncherProfile, String> {
    let raw = mrpack_base64
        .trim()
        .split(',')
        .last()
        .unwrap_or(mrpack_base64.trim());
    let bytes = B64
        .decode(raw)
        .map_err(|_| "No se pudo decodificar el archivo .mrpack.".to_string())?;

    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("El archivo no es un .mrpack ZIP válido: {e}"))?;

    let index_json = {
        let mut entry = archive
            .by_name("modrinth.index.json")
            .map_err(|_| "El archivo no contiene modrinth.index.json.".to_string())?;
        let mut s = String::new();
        entry.read_to_string(&mut s).map_err(|e| e.to_string())?;
        s
    };

    let index: MrpackIndex = serde_json::from_str(&index_json)
        .map_err(|e| format!("modrinth.index.json inválido: {e}"))?;

    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .unwrap_or_else(|| "1.21.4".to_string());

    let (loader, loader_version) = if let Some(v) = index.dependencies.get("fabric-loader") {
        (Modloader::Fabric, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("neoforge") {
        (Modloader::NeoForge, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("forge") {
        (Modloader::Forge, Some(v.clone()))
    } else {
        (Modloader::Vanilla, None)
    };

    let pack_name = index
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("Modpack {mc_version}"));
    let safe_slug: String = pack_name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(24)
        .collect();
    let profile_id = format!(
        "mrpack-{}-{}",
        safe_slug.trim_matches('-'),
        chrono::Utc::now().timestamp() % 10000
    );

    let instance_dir = data_dir.join("instances").join(&profile_id);
    fs::create_dir_all(&instance_dir).map_err(|e| e.to_string())?;

    // Extract overrides/ and client-overrides/ safely
    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            continue;
        };
        let name = entry.name().to_string();
        let stripped = name
            .strip_prefix("overrides/")
            .or_else(|| name.strip_prefix("client-overrides/"));
        let Some(rel_str) = stripped else {
            continue;
        };
        let Some(rel_path) = sanitize_rel_path(rel_str) else {
            continue;
        };
        let out_path = instance_dir.join(rel_path);
        if entry.is_dir() {
            let _ = fs::create_dir_all(&out_path);
        } else {
            if let Some(parent) = out_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(mut out_file) = fs::File::create(&out_path) {
                let _ = io::copy(&mut entry, &mut out_file);
            }
        }
    }

    // Download client-compatible files from Modrinth CDN
    let mut installed_mods = Vec::new();
    for file in index.files {
        if file
            .env
            .as_ref()
            .and_then(|e| e.client.as_deref())
            == Some("unsupported")
        {
            continue;
        }
        let Some(rel_path) = sanitize_rel_path(&file.path) else {
            continue;
        };
        let Some(dl_url) = file.downloads.first() else {
            continue;
        };
        if !dl_url.starts_with("https://") {
            continue;
        }
        let dest = instance_dir.join(&rel_path);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(resp) = http.get(dl_url).send().await {
            if resp.status().is_success() {
                if let Ok(data) = resp.bytes().await {
                    let _ = fs::write(&dest, &data);
                    if file.path.starts_with("mods/") {
                        if let Some(stem) = dest.file_stem().and_then(|s| s.to_str()) {
                            installed_mods.push(stem.to_string());
                        }
                    }
                }
            }
        }
    }

    Ok(LauncherProfile {
        id: profile_id,
        name: pack_name,
        mc_version,
        loader,
        loader_version,
        optimization: OptimizationPreset::Balanced,
        bundle_perf_mods: false,
        installed_mods,
        installed_shaders: vec![],
        installed_resourcepacks: vec![],
        quick_play_server: None,
        last_played: Some("Importado (.mrpack)".into()),
    })
}

/// Exports a launcher profile's mods, shaders, resourcepacks and configs as a shareable `.mrpack`.
pub fn export_profile_mrpack(data_dir: &Path, profile: &LauncherProfile) -> Result<String, String> {
    let instance_dir = data_dir.join("instances").join(&profile.id);
    let export_dir = data_dir.join("exports");
    fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;

    let out_path = export_dir.join(format!("{}.mrpack", profile.id));
    let file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut deps = serde_json::Map::new();
    deps.insert("minecraft".into(), json!(profile.mc_version));
    match profile.loader {
        Modloader::Fabric => {
            deps.insert(
                "fabric-loader".into(),
                json!(profile.loader_version.clone().unwrap_or_else(|| "0.16.14".into())),
            );
        }
        Modloader::NeoForge => {
            deps.insert(
                "neoforge".into(),
                json!(profile.loader_version.clone().unwrap_or_else(|| "21.4.0".into())),
            );
        }
        Modloader::Forge => {
            deps.insert(
                "forge".into(),
                json!(profile.loader_version.clone().unwrap_or_else(|| "latest".into())),
            );
        }
        Modloader::Vanilla => {}
    }

    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1.0.0",
        "name": profile.name,
        "summary": "Exportado desde AmoraLauncher",
        "files": [],
        "dependencies": deps
    });

    zip.start_file("modrinth.index.json", opts)
        .map_err(|e| e.to_string())?;
    zip.write_all(serde_json::to_string_pretty(&index).unwrap().as_bytes())
        .map_err(|e| e.to_string())?;

    // Include mods/, shaderpacks/, resourcepacks/, config/ inside overrides/
    for folder in ["mods", "shaderpacks", "resourcepacks", "config"] {
        let dir = instance_dir.join(folder);
        if dir.is_dir() {
            add_dir_to_zip(&mut zip, &dir, &format!("overrides/{folder}"), opts)?;
        }
    }

    zip.finish().map_err(|e| e.to_string())?;
    Ok(out_path.to_string_lossy().to_string())
}

fn add_dir_to_zip<W: Write + io::Seek>(
    zip: &mut ZipWriter<W>,
    src_dir: &Path,
    prefix: &str,
    opts: SimpleFileOptions,
) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(src_dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let zip_name = format!("{prefix}/{name}");
        if path.is_dir() {
            add_dir_to_zip(zip, &path, &zip_name, opts)?;
        } else if let Ok(bytes) = fs::read(&path) {
            zip.start_file(zip_name, opts).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Checks Modrinth for the latest compatible `.jar` of every installed mod in the profile.
pub async fn update_profile_mods(
    http: &reqwest::Client,
    data_dir: &Path,
    profile: &LauncherProfile,
) -> Result<Vec<String>, String> {
    let mods_dir = data_dir.join("instances").join(&profile.id).join("mods");
    fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let loader_str = profile.loader.as_modrinth_loader();

    let mut updated = Vec::new();
    for slug in &profile.installed_mods {
        let url = format!(
            "https://api.modrinth.com/v2/project/{}/version?loaders=%5B%22{}%22%5D&game_versions=%5B%22{}%22%5D",
            slug, loader_str, profile.mc_version
        );
        let Ok(resp) = http.get(&url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(versions) = resp.json::<Vec<serde_json::Value>>().await else {
            continue;
        };
        let Some(latest) = versions.first() else {
            continue;
        };
        let Some(files) = latest["files"].as_array() else {
            continue;
        };
        let primary = files
            .iter()
            .find(|f| f["primary"].as_bool() == Some(true))
            .or_else(|| files.first());
        let (Some(dl_url), Some(fname)) = (
            primary.and_then(|f| f["url"].as_str()),
            primary.and_then(|f| f["filename"].as_str()),
        ) else {
            continue;
        };
        let dest = mods_dir.join(fname);
        if dest.exists() {
            continue;
        }
        if let Ok(dl) = http.get(dl_url).send().await {
            if dl.status().is_success() {
                if let Ok(bytes) = dl.bytes().await {
                    if fs::write(&dest, &bytes).is_ok() {
                        updated.push(format!("{slug} → {fname}"));
                    }
                }
            }
        }
    }
    Ok(updated)
}

/// Copies worlds (`saves/`) and `screenshots/` from the official `.minecraft` directory into an instance.
pub fn import_official_minecraft(data_dir: &Path, profile_id: &str) -> Result<String, String> {
    let official_dir = if cfg!(target_os = "windows") {
        dirs::data_dir().map(|d| d.join(".minecraft"))
    } else {
        dirs::home_dir().map(|d| d.join(".minecraft"))
    }
    .ok_or_else(|| "No se pudo localizar la carpeta .minecraft oficial.".to_string())?;

    if !official_dir.exists() {
        return Err(format!("No se encontró {:?} en este equipo.", official_dir));
    }

    let inst_dir = data_dir.join("instances").join(profile_id);
    let mut copied_worlds = 0usize;
    let mut copied_shots = 0usize;

    let src_saves = official_dir.join("saves");
    if src_saves.is_dir() {
        let dst_saves = inst_dir.join("saves");
        let _ = fs::create_dir_all(&dst_saves);
        if let Ok(entries) = fs::read_dir(&src_saves) {
            for e in entries.flatten() {
                if e.path().is_dir() {
                    let target = dst_saves.join(e.file_name());
                    if !target.exists() && copy_dir_recursive(&e.path(), &target).is_ok() {
                        copied_worlds += 1;
                    }
                }
            }
        }
    }

    let src_shots = official_dir.join("screenshots");
    if src_shots.is_dir() {
        let dst_shots = inst_dir.join("screenshots");
        let _ = fs::create_dir_all(&dst_shots);
        if let Ok(entries) = fs::read_dir(&src_shots) {
            for e in entries.flatten() {
                if e.path().is_file() {
                    let target = dst_shots.join(e.file_name());
                    if !target.exists() && fs::copy(e.path(), target).is_ok() {
                        copied_shots += 1;
                    }
                }
            }
        }
    }

    Ok(format!(
        "Importados {copied_worlds} mundos y {copied_shots} capturas desde .minecraft."
    ))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
