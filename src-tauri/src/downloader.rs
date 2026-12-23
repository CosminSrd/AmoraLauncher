use crate::system::detect_java_runtimes;
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub sha256: Option<String>,
    pub expected_size: Option<u64>,
}

/// Checks if a file exists on disk. When `expected_size` is provided and matches the file length,
/// skips expensive full SHA-1 re-hashing for fast repeated launches across thousands of assets.
pub fn is_file_valid(path: &Path, expected_sha1: Option<&str>) -> bool {
    is_file_valid_fast(path, expected_sha1, None)
}

pub fn is_file_valid_fast(
    path: &Path,
    expected_sha1: Option<&str>,
    expected_size: Option<u64>,
) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 {
        return false;
    }
    if let Some(size) = expected_size.filter(|&s| s > 0) {
        return meta.len() == size;
    }
    let Some(expected) = expected_sha1.filter(|s| !s.is_empty()) else {
        return true;
    };

    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 32 * 1024];
    loop {
        let Ok(n) = file.read(&mut buf) else {
            return false;
        };
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let hex = format!("{:x}", hasher.finalize());
    hex.eq_ignore_ascii_case(expected)
}

#[derive(Debug, Clone)]
pub struct BatchDownloadStats {
    pub downloaded: usize,
    pub cached: usize,
}

/// Filters already-cached files and downloads missing items in parallel with bounded concurrency,
/// atomic `.amora.part` file writes, byte speed reporting (MB/s), cancellation, and integrity verification.
pub async fn download_parallel<F>(
    client: &reqwest::Client,
    items: Vec<DownloadItem>,
    concurrency: usize,
    cancel_flag: Option<Arc<AtomicBool>>,
    on_progress: F,
) -> Result<BatchDownloadStats, String>
where
    F: Fn(usize, usize, f64) + Send + Sync + 'static,
{
    if items.is_empty() {
        return Ok(BatchDownloadStats {
            downloaded: 0,
            cached: 0,
        });
    }

    // Check local cache in a blocking thread so thousands of stat checks don't stall async tasks
    let pending_check = tokio::task::spawn_blocking(move || {
        let mut to_download = Vec::new();
        let mut cached = 0usize;
        for item in items {
            if is_file_valid_fast(&item.dest, item.sha1.as_deref(), item.expected_size) {
                cached += 1;
            } else {
                to_download.push(item);
            }
        }
        (to_download, cached)
    })
    .await
    .map_err(|e| format!("Error verificando caché local: {}", e))?;

    let (missing, cached) = pending_check;
    let total_missing = missing.len();
    if total_missing == 0 {
        on_progress(0, 0, 0.0);
        return Ok(BatchDownloadStats {
            downloaded: 0,
            cached,
        });
    }

    let concurrency = concurrency.clamp(2, 24);
    let completed = Arc::new(AtomicUsize::new(0));
    let total_bytes = Arc::new(AtomicU64::new(0));
    let started = Instant::now();
    let progress_cb = Arc::new(on_progress);

    let mut stream = futures_util::stream::iter(missing)
        .map(|item| {
            let client_clone = client.clone();
            let completed_clone = Arc::clone(&completed);
            let bytes_clone = Arc::clone(&total_bytes);
            let cancel_clone = cancel_flag.clone();
            let cb_clone = Arc::clone(&progress_cb);
            async move {
                if cancel_clone
                    .as_ref()
                    .is_some_and(|f| f.load(Ordering::Relaxed))
                {
                    return Err("Descarga cancelada por el usuario.".to_string());
                }
                download_single_with_retry(
                    &client_clone,
                    &item,
                    3,
                    Some(bytes_clone.as_ref()),
                    cancel_clone.as_deref(),
                )
                .await?;
                let done = completed_clone.fetch_add(1, Ordering::Relaxed) + 1;
                if done == total_missing || done % 10 == 0 || total_missing < 30 {
                    let elapsed = started.elapsed().as_secs_f64().max(0.05);
                    let mb_s = (bytes_clone.load(Ordering::Relaxed) as f64)
                        / (1024.0 * 1024.0)
                        / elapsed;
                    cb_clone(done, total_missing, mb_s);
                }
                Ok::<(), String>(())
            }
        })
        .buffer_unordered(concurrency);

    while let Some(res) = stream.next().await {
        res?;
    }

    Ok(BatchDownloadStats {
        downloaded: total_missing,
        cached,
    })
}

fn is_non_retryable_http(err: &str) -> bool {
    if err.contains("cancelada por el usuario") {
        return true;
    }
    if let Some(rest) = err.strip_prefix("HTTP ") {
        if let Some(code_str) = rest.split_whitespace().next() {
            if let Ok(code) = code_str.parse::<u16>() {
                return (400..500).contains(&code) && code != 408 && code != 429;
            }
        }
    }
    false
}

async fn download_single_with_retry(
    client: &reqwest::Client,
    item: &DownloadItem,
    attempts: u8,
    bytes_counter: Option<&AtomicU64>,
    cancel_flag: Option<&AtomicBool>,
) -> Result<(), String> {
    let mut last_err = String::new();
    for attempt in 1..=attempts {
        if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
            return Err("Descarga cancelada por el usuario.".to_string());
        }
        match download_single_once(client, item, bytes_counter, cancel_flag).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                if is_non_retryable_http(&e) {
                    return Err(e);
                }
                last_err = e;
                if attempt < attempts {
                    tokio::time::sleep(std::time::Duration::from_millis(250 * u64::from(attempt)))
                        .await;
                }
            }
        }
    }
    Err(last_err)
}

fn part_path_for(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".amora.part");
    dest.with_file_name(name)
}

async fn download_single_once(
    client: &reqwest::Client,
    item: &DownloadItem,
    bytes_counter: Option<&AtomicU64>,
    cancel_flag: Option<&AtomicBool>,
) -> Result<(), String> {
    if let Some(parent) = item.dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Error creando carpeta {:?}: {}", parent, e))?;
    }

    let resp = client
        .get(&item.url)
        .send()
        .await
        .map_err(|e| format!("Error descargando {}: {}", item.url, e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {} al descargar {}", resp.status().as_u16(), item.url));
    }

    let tmp_path = part_path_for(&item.dest);
    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .map_err(|e| format!("No se pudo escribir {:?}: {}", tmp_path, e))?;

    let mut sha1_hasher = item.sha1.as_ref().filter(|s| !s.is_empty()).map(|_| Sha1::new());
    let mut sha256_hasher = item
        .sha256
        .as_ref()
        .filter(|s| !s.is_empty())
        .map(|_| Sha256::new());
    let mut stream = resp.bytes_stream();

    let stream_res: Result<(), String> = async {
        while let Some(chunk_res) = stream.next().await {
            if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
                return Err("Descarga cancelada por el usuario.".to_string());
            }
            let chunk =
                chunk_res.map_err(|e| format!("Corte de red descargando {}: {}", item.url, e))?;
            if let Some(ref mut h) = sha1_hasher {
                h.update(&chunk);
            }
            if let Some(ref mut h) = sha256_hasher {
                h.update(&chunk);
            }
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("Error guardando {:?}: {}", tmp_path, e))?;
            if let Some(counter) = bytes_counter {
                counter.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            }
        }
        file.flush()
            .await
            .map_err(|e| format!("Error vaciando buffer {:?}: {}", tmp_path, e))?;
        Ok(())
    }
    .await;

    drop(file);
    if let Err(err) = stream_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err);
    }

    if let (Some(expected), Some(hasher)) = (item.sha1.as_deref().filter(|s| !s.is_empty()), sha1_hasher) {
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(format!(
                "SHA-1 inválido en {:?} (esperado {}, recibido {})",
                item.dest, expected, actual
            ));
        }
    }

    if let (Some(expected), Some(hasher)) = (item.sha256.as_deref().filter(|s| !s.is_empty()), sha256_hasher) {
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(format!(
                "SHA-256 inválido en {:?} (esperado {}, recibido {})",
                item.dest, expected, actual
            ));
        }
    }

    if let Err(e) = tokio::fs::rename(&tmp_path, &item.dest).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(format!("Error moviendo archivo descargado {:?}: {}", item.dest, e));
    }
    Ok(())
}

/// Extracts native shared libraries (.so / .dll / .dylib) from legacy classifier JARs into `natives_dir`.
pub fn extract_natives_jar(jar_path: &Path, natives_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(natives_dir)
        .map_err(|e| format!("No se pudo crear carpeta natives: {}", e))?;

    let file =
        File::open(jar_path).map_err(|e| format!("No se pudo abrir {:?}: {}", jar_path, e))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("JAR nativo inválido {:?}: {}", jar_path, e))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Error leyendo entrada ZIP: {}", e))?;
        let name = entry.name().to_string();
        if entry.is_dir() || name.starts_with("META-INF/") || name.ends_with(".git") || name.ends_with(".sha1") {
            continue;
        }
        let Some(file_name) = Path::new(&name).file_name() else {
            continue;
        };
        let out_path = natives_dir.join(file_name);
        let mut out_file = File::create(&out_path)
            .map_err(|e| format!("Error extrayendo nativo {:?}: {}", out_path, e))?;
        std::io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("Error copiando nativo {:?}: {}", out_path, e))?;
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct AdoptiumAsset {
    binary: Option<AdoptiumBinary>,
}

#[derive(serde::Deserialize)]
struct AdoptiumBinary {
    package: Option<AdoptiumPackage>,
}

#[derive(serde::Deserialize)]
struct AdoptiumPackage {
    link: String,
    checksum: Option<String>,
}

async fn resolve_adoptium_jre(
    client: &reqwest::Client,
    major: u32,
    os: &str,
    arch: &str,
) -> (String, Option<String>) {
    let fallback_url = format!(
        "https://api.adoptium.net/v3/binary/latest/{}/ga/{}/{}/jre/hotspot/normal/eclipse",
        major, os, arch
    );
    let meta_url = format!(
        "https://api.adoptium.net/v3/assets/latest/{}/hotspot?os={}&architecture={}&image_type=jre&jvm_impl=hotspot&vendor=eclipse",
        major, os, arch
    );
    if let Ok(resp) = client.get(&meta_url).send().await {
        if resp.status().is_success() {
            if let Ok(assets) = resp.json::<Vec<AdoptiumAsset>>().await {
                if let Some(pkg) = assets
                    .into_iter()
                    .find_map(|a| a.binary.and_then(|b| b.package))
                {
                    return (pkg.link, pkg.checksum);
                }
            }
        }
    }
    (fallback_url, None)
}

/// Finds a compatible local Java binary or automatically provisions a portable Eclipse Temurin JRE.
pub async fn ensure_java_runtime(
    client: &reqwest::Client,
    data_dir: &Path,
    required_major: u32,
    preferred_path: Option<&str>,
) -> Result<String, String> {
    if let Some(custom) = preferred_path.filter(|p| !p.trim().is_empty()) {
        if Path::new(custom).exists() {
            return Ok(custom.to_string());
        }
    }

    // 1. Check portable runtimes previously downloaded & fully extracted by AmoraLauncher
    let portable_root = data_dir.join("runtimes").join(format!("java-{}", required_major));
    let ready_marker = portable_root.join(".ready");
    if ready_marker.exists() {
        if let Some(bin) = find_java_in_dir(&portable_root) {
            return Ok(bin.to_string_lossy().to_string());
        }
    } else if let Some(bin) = find_java_in_dir(&portable_root) {
        // Legacy portable runtime installed before .ready marker existed
        if crate::system::probe_java_major(&bin).is_some() {
            let _ = std::fs::write(&ready_marker, b"ok");
            return Ok(bin.to_string_lossy().to_string());
        }
    }

    // 2. Check system-installed Java runtimes for an exact major version match
    let runtimes = detect_java_runtimes();
    if let Some(exact) = runtimes.iter().find(|r| r.major == required_major) {
        return Ok(exact.path.clone());
    }

    // 3. Auto-download portable Eclipse Temurin JRE from Adoptium API v3 with SHA-256 verification
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "mac",
        _ => "linux",
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "aarch64",
        "x86" => "x32",
        _ => "x64",
    };

    let (url, sha256) = resolve_adoptium_jre(client, required_major, os, arch).await;

    std::fs::create_dir_all(&portable_root)
        .map_err(|e| format!("Error creando carpeta de runtime Java: {}", e))?;

    let archive_ext = if os == "windows" { "zip" } else { "tar.gz" };
    let archive_path = portable_root.join(format!("temurin-jre.{}", archive_ext));

    download_single_with_retry(
        client,
        &DownloadItem {
            url,
            dest: archive_path.clone(),
            sha1: None,
            sha256,
            expected_size: None,
        },
        2,
        None,
        None,
    )
    .await?;

    let extract_root = portable_root.clone();
    let archive_for_extract = archive_path.clone();
    let marker_for_extract = ready_marker.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        if archive_ext == "zip" {
            let f = File::open(&archive_for_extract).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
                let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                    continue;
                };
                let target = extract_root.join(rel);
                if entry.is_dir() {
                    let _ = std::fs::create_dir_all(&target);
                } else {
                    if let Some(p) = target.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    let mut out = File::create(&target).map_err(|e| e.to_string())?;
                    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                    let _ = out.flush();
                }
            }
        } else {
            let f = File::open(&archive_for_extract).map_err(|e| e.to_string())?;
            let gz = GzDecoder::new(f);
            let mut tar = tar::Archive::new(gz);
            tar.unpack(&extract_root).map_err(|e| e.to_string())?;
        }
        let _ = std::fs::remove_file(&archive_for_extract);
        let _ = std::fs::write(&marker_for_extract, b"ok");
        Ok(())
    })
    .await
    .map_err(|e| format!("Error descomprimiendo Java portable: {}", e))??;

    find_java_in_dir(&portable_root)
        .map(|p| p.to_string_lossy().to_string())
        .ok_or_else(|| "No se encontró el binario java tras descomprimir Temurin JRE".to_string())
}

fn find_java_in_dir(root: &Path) -> Option<PathBuf> {
    let exe = if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    };
    let direct = root.join("bin").join(exe);
    if direct.exists() {
        return Some(direct);
    }
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let sub = entry.path();
        let candidate = sub.join("bin").join(exe);
        if candidate.exists() {
            return Some(candidate);
        }
        let mac_candidate = sub.join("Contents/Home/bin").join(exe);
        if mac_candidate.exists() {
            return Some(mac_candidate);
        }
    }
    None
}
