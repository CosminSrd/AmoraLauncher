use crate::downloader::{
    download_parallel, ensure_java_runtime, extract_natives_jar, DownloadItem,
};
use crate::models::{Account, AccountKind, LauncherProfile, LauncherSettings, Modloader};
use crate::system::{build_optimized_jvm_flags, probe_java_major, required_java_for_mc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tokio::process::Command as AsyncCommand;

#[derive(Debug, Clone)]
pub struct PreparedLaunch {
    pub java_bin: String,
    pub full_args: Vec<String>,
    pub instance_dir: PathBuf,
    pub downloaded_files: usize,
    pub cached_files: usize,
    pub hide_on_launch: bool,
}

#[derive(Deserialize)]
struct ManifestRoot {
    versions: Vec<ManifestVersionEntry>,
}

#[derive(Deserialize)]
struct ManifestVersionEntry {
    id: String,
    url: String,
    sha1: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MojangJavaVersion {
    major_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MojangVersionJson {
    id: String,
    #[serde(rename = "type")]
    version_type: Option<String>,
    java_version: Option<MojangJavaVersion>,
    main_class: String,
    minecraft_arguments: Option<String>,
    arguments: Option<MojangArguments>,
    asset_index: MojangAssetIndexRef,
    downloads: MojangDownloads,
    libraries: Vec<MojangLibrary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MojangArguments {
    #[serde(default)]
    game: Vec<Value>,
    #[serde(default)]
    jvm: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MojangAssetIndexRef {
    id: String,
    url: String,
    sha1: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MojangDownloads {
    client: MojangArtifact,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MojangArtifact {
    path: Option<String>,
    sha1: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MojangLibrary {
    name: String,
    downloads: Option<MojangLibDownloads>,
    url: Option<String>,
    rules: Option<Vec<MojangRule>>,
    natives: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MojangLibDownloads {
    artifact: Option<MojangArtifact>,
    classifiers: Option<HashMap<String, MojangArtifact>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MojangRule {
    action: String,
    os: Option<MojangOsRule>,
    features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MojangOsRule {
    name: Option<String>,
    arch: Option<String>,
}

#[derive(Deserialize)]
struct AssetIndexFile {
    objects: HashMap<String, AssetObject>,
}

#[derive(Deserialize)]
struct AssetObject {
    hash: String,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoaderOverlayJson {
    id: String,
    main_class: String,
    minecraft_arguments: Option<String>,
    arguments: Option<MojangArguments>,
    libraries: Vec<MojangLibrary>,
}

#[derive(Deserialize)]
struct FabricLoaderEntry {
    loader: FabricLoaderVer,
}

#[derive(Deserialize)]
struct FabricLoaderVer {
    version: String,
    stable: bool,
}

#[derive(Deserialize)]
struct ForgePromotions {
    promos: HashMap<String, String>,
}

pub fn current_mojang_os() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "osx",
        _ => "linux",
    }
}

/// Evaluates Mojang OS/arch/feature rules accurately across Windows, macOS, and Linux.
fn evaluate_rules(rules: Option<&[MojangRule]>) -> bool {
    let Some(rule_list) = rules else {
        return true;
    };
    if rule_list.is_empty() {
        return true;
    }

    let mut allowed = false;
    let host_os = current_mojang_os();
    let host_arch = std::env::consts::ARCH;

    for rule in rule_list {
        if rule.features.as_ref().is_some_and(|f| !f.is_empty()) {
            continue;
        }

        let os_matches = match &rule.os {
            None => true,
            Some(os_rule) => {
                let name_ok = os_rule
                    .name
                    .as_deref()
                    .map(|n| n == host_os)
                    .unwrap_or(true);
                let arch_ok = os_rule
                    .arch
                    .as_deref()
                    .map(|a| {
                        if a == "x86" {
                            host_arch == "x86"
                        } else {
                            host_arch.contains(a)
                        }
                    })
                    .unwrap_or(true);
                name_ok && arch_ok
            }
        };

        if os_matches {
            allowed = rule.action == "allow";
        }
    }

    allowed
}

/// Converts Maven coordinates `group:artifact:version[:classifier][@ext]` to a relative repository path.
pub fn maven_coord_to_relpath(coord: &str) -> Option<String> {
    let (clean_coord, ext) = match coord.split_once('@') {
        Some((c, e)) => (c, e),
        None => (coord, "jar"),
    };
    let parts: Vec<&str> = clean_coord.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group_path = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let file_name = if parts.len() >= 4 {
        format!("{}-{}-{}.{}", artifact, version, parts[3], ext)
    } else {
        format!("{}-{}.{}", artifact, version, ext)
    };
    Some(format!("{}/{}/{}/{}", group_path, artifact, version, file_name))
}

/// Returns a deduplication key `group:artifact[:classifier]` so loader libraries cleanly override older vanilla ones.
pub fn maven_dedup_key(coord: &str) -> String {
    let clean = coord.split('@').next().unwrap_or(coord);
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.as_slice() {
        [group, artifact, _, classifier, ..] => format!("{}:{}:{}", group, artifact, classifier),
        [group, artifact, ..] => format!("{}:{}", group, artifact),
        _ => clean.to_string(),
    }
}

async fn fetch_or_load_vanilla_json(
    client: &reqwest::Client,
    data_dir: &Path,
    mc_version: &str,
) -> Result<MojangVersionJson, String> {
    let json_path = data_dir
        .join("versions")
        .join(mc_version)
        .join(format!("{}.json", mc_version));

    if let Ok(cached_raw) = tokio::fs::read_to_string(&json_path).await {
        if let Ok(parsed) = serde_json::from_str::<MojangVersionJson>(&cached_raw) {
            return Ok(parsed);
        }
    }

    let manifest: ManifestRoot = client
        .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await
        .map_err(|e| format!("Error consultando manifiesto de Mojang: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Manifiesto de Mojang inválido: {}", e))?;

    let entry = manifest
        .versions
        .into_iter()
        .find(|v| v.id == mc_version)
        .ok_or_else(|| format!("La versión {} no existe en el manifiesto oficial de Mojang.", mc_version))?;

    download_parallel(
        client,
        vec![DownloadItem {
            url: entry.url,
            dest: json_path.clone(),
            sha1: entry.sha1,
            sha256: None,
            expected_size: None,
        }],
        2,
        None,
        |_, _, _| {},
    )
    .await?;

    let raw = tokio::fs::read_to_string(&json_path)
        .await
        .map_err(|e| format!("Error leyendo {:?}: {}", json_path, e))?;
    serde_json::from_str::<MojangVersionJson>(&raw)
        .map_err(|e| format!("JSON de versión Mojang inválido: {}", e))
}

async fn fetch_or_load_fabric_json(
    client: &reqwest::Client,
    data_dir: &Path,
    mc_version: &str,
    preferred_loader: Option<&str>,
) -> Result<LoaderOverlayJson, String> {
    let loader_ver = if let Some(v) = preferred_loader.filter(|s| !s.trim().is_empty()) {
        v.to_string()
    } else {
        let url = format!(
            "https://meta.fabricmc.net/v2/versions/loader/{}",
            mc_version
        );
        let loaders: Vec<FabricLoaderEntry> = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Error consultando Fabric Meta: {}", e))?
            .json()
            .await
            .map_err(|e| format!("Respuesta inválida de Fabric Meta: {}", e))?;

        loaders
            .iter()
            .find(|l| l.loader.stable)
            .or_else(|| loaders.first())
            .map(|l| l.loader.version.clone())
            .ok_or_else(|| format!("Fabric aún no soporta Minecraft {}.", mc_version))?
    };

    let cache_path = data_dir
        .join("versions")
        .join(format!("{}-fabric-{}", mc_version, loader_ver))
        .join("profile.json");

    if let Ok(raw) = tokio::fs::read_to_string(&cache_path).await {
        if let Ok(parsed) = serde_json::from_str::<LoaderOverlayJson>(&raw) {
            return Ok(parsed);
        }
    }

    let profile_url = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json",
        mc_version, loader_ver
    );
    download_parallel(
        client,
        vec![DownloadItem {
            url: profile_url,
            dest: cache_path.clone(),
            sha1: None,
            sha256: None,
            expected_size: None,
        }],
        2,
        None,
        |_, _, _| {},
    )
    .await?;

    let raw = tokio::fs::read_to_string(&cache_path)
        .await
        .map_err(|e| format!("Error leyendo perfil Fabric: {}", e))?;
    serde_json::from_str::<LoaderOverlayJson>(&raw)
        .map_err(|e| format!("Perfil JSON de Fabric inválido: {}", e))
}

/// Computes the NeoForge Maven prefix for a Minecraft version:
/// `1.21.4` -> `21.4.`, `1.21` -> `21.0.`, `26.3` -> `26.3.`.
pub fn neoforge_prefix_for_mc(mc_version: &str) -> String {
    let parts: Vec<&str> = mc_version.split('.').collect();
    match parts.as_slice() {
        ["1", minor, patch] => format!("{}.{}.", minor, patch),
        ["1", minor] => format!("{}.0.", minor),
        [major, minor, ..] => format!("{}.{}.", major, minor),
        _ => format!("{}.", mc_version),
    }
}

async fn resolve_latest_neoforge_version(
    client: &reqwest::Client,
    mc_version: &str,
) -> Result<String, String> {
    let xml = client
        .get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml")
        .send()
        .await
        .map_err(|e| format!("Error consultando Maven de NeoForge: {}", e))?
        .text()
        .await
        .map_err(|e| format!("Error leyendo metadata de NeoForge: {}", e))?;

    let prefix = neoforge_prefix_for_mc(mc_version);
    let mut latest: Option<String> = None;
    for chunk in xml.split("<version>").skip(1) {
        if let Some(ver) = chunk.split("</version>").next() {
            let trimmed = ver.trim();
            if trimmed.starts_with(&prefix) && !trimmed.contains("alpha") {
                latest = Some(trimmed.to_string());
            }
        }
    }

    latest.ok_or_else(|| {
        format!(
            "No se encontró versión oficial de NeoForge para Minecraft {} (prueba Fabric o Forge).",
            mc_version
        )
    })
}

async fn resolve_latest_forge_version(
    client: &reqwest::Client,
    mc_version: &str,
) -> Result<String, String> {
    let promos: ForgePromotions = client
        .get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
        .send()
        .await
        .map_err(|e| format!("Error consultando promociones de Forge: {}", e))?
        .json()
        .await
        .map_err(|e| format!("JSON de Forge inválido: {}", e))?;

    let rec_key = format!("{}-recommended", mc_version);
    let lat_key = format!("{}-latest", mc_version);

    promos
        .promos
        .get(&rec_key)
        .or_else(|| promos.promos.get(&lat_key))
        .cloned()
        .ok_or_else(|| {
            format!(
                "Forge no tiene compilación disponible para Minecraft {}.",
                mc_version
            )
        })
}

/// Downloads and executes the official NeoForge or Forge headless client installer once,
/// caching the resulting `versions/<id>/<id>.json` and patched libraries in `data_dir`.
async fn install_or_load_forge_like_json<F>(
    client: &reqwest::Client,
    data_dir: &Path,
    java_bin: &str,
    mc_version: &str,
    loader: &Modloader,
    on_stage: &F,
) -> Result<LoaderOverlayJson, String>
where
    F: Fn(&str, u8),
{
    let (version_id, installer_url, installer_name) = match loader {
        Modloader::NeoForge => {
            on_stage("Resolviendo última versión de NeoForge...", 18);
            let nf_ver = resolve_latest_neoforge_version(client, mc_version).await?;
            let vid = format!("neoforge-{}", nf_ver);
            let url = format!(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/{0}/neoforge-{0}-installer.jar",
                nf_ver
            );
            (vid, url, format!("neoforge-{}-installer.jar", nf_ver))
        }
        Modloader::Forge => {
            on_stage("Resolviendo versión recomendada de Forge...", 18);
            let forge_ver = resolve_latest_forge_version(client, mc_version).await?;
            let vid = format!("{}-forge-{}", mc_version, forge_ver);
            let full_ver = format!("{}-{}", mc_version, forge_ver);
            let url = format!(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/{0}/forge-{0}-installer.jar",
                full_ver
            );
            (vid, url, format!("forge-{}-installer.jar", full_ver))
        }
        _ => return Err("Loader no soportado por instalador Forge/NeoForge".to_string()),
    };

    let version_json_path = data_dir
        .join("versions")
        .join(&version_id)
        .join(format!("{}.json", version_id));

    if let Ok(raw) = tokio::fs::read_to_string(&version_json_path).await {
        if let Ok(parsed) = serde_json::from_str::<LoaderOverlayJson>(&raw) {
            return Ok(parsed);
        }
    }

    // Ensure minimal launcher_profiles.json exists so official Forge/NeoForge installers accept data_dir
    let profiles_json = data_dir.join("launcher_profiles.json");
    if !profiles_json.exists() {
        let _ = tokio::fs::write(&profiles_json, r#"{"profiles":{}}"#).await;
    }

    let installers_dir = data_dir.join("installers");
    let installer_jar = installers_dir.join(&installer_name);

    on_stage(&format!("Descargando instalador {}...", version_id), 21);
    download_parallel(
        client,
        vec![DownloadItem {
            url: installer_url,
            dest: installer_jar.clone(),
            sha1: None,
            sha256: None,
            expected_size: None,
        }],
        2,
        None,
        |_, _, _| {},
    )
    .await?;

    on_stage(
        &format!("Instalando y parcheando {} (solo la 1ª vez)...", version_id),
        24,
    );

    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut std_cmd = std::process::Command::new(java_bin);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std_cmd.creation_flags(0x08000000);
    }

    let output = AsyncCommand::from(std_cmd)
        .arg("-jar")
        .arg(&installer_jar)
        .arg("--installClient")
        .arg(data_dir)
        .output()
        .await
        .map_err(|e| format!("Error ejecutando instalador {}: {}", version_id, e))?;

    if !output.status.success() {
        let stderr_tail = String::from_utf8_lossy(&output.stderr);
        let stdout_tail = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "El instalador {} falló ({}). {} {}",
            version_id,
            output.status,
            stderr_tail.lines().last().unwrap_or(""),
            stdout_tail.lines().last().unwrap_or("")
        ));
    }

    // Read generated profile JSON (sometimes Forge names the folder slightly differently; check exact first)
    let resolved_path = if version_json_path.exists() {
        version_json_path
    } else {
        find_installed_loader_json(data_dir, mc_version, loader).ok_or_else(|| {
            format!(
                "Instalación de {} completada pero no se encontró {}.json en versions/",
                version_id, version_id
            )
        })?
    };

    let raw = tokio::fs::read_to_string(&resolved_path)
        .await
        .map_err(|e| format!("Error leyendo JSON generado {:?}: {}", resolved_path, e))?;
    serde_json::from_str::<LoaderOverlayJson>(&raw)
        .map_err(|e| format!("JSON generado por {} inválido: {}", version_id, e))
}

fn sanitize_filename(raw: &str) -> Option<String> {
    Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(str::to_string)
}

fn find_installed_loader_json(
    data_dir: &Path,
    mc_version: &str,
    loader: &Modloader,
) -> Option<PathBuf> {
    let keyword = match loader {
        Modloader::NeoForge => "neoforge",
        Modloader::Forge => "forge",
        _ => return None,
    };
    let entries = std::fs::read_dir(data_dir.join("versions")).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.to_lowercase().contains(keyword) && name.contains(mc_version) {
            let candidate = entry.path().join(format!("{}.json", name));
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

#[derive(Deserialize)]
struct ModrinthVersionResp {
    #[serde(default)]
    version_type: Option<String>,
    files: Vec<ModrinthFile>,
    dependencies: Vec<ModrinthDep>,
}

fn pick_best_modrinth_version(versions: Vec<ModrinthVersionResp>) -> Option<ModrinthVersionResp> {
    if versions.is_empty() {
        return None;
    }
    let idx = versions
        .iter()
        .position(|v| v.version_type.as_deref() == Some("release"))
        .or_else(|| {
            versions
                .iter()
                .position(|v| v.version_type.as_deref() == Some("beta"))
        })
        .unwrap_or(0);
    versions.into_iter().nth(idx)
}

#[derive(Deserialize)]
struct ModrinthFile {
    url: String,
    filename: String,
    primary: bool,
    size: Option<u64>,
    hashes: ModrinthHashes,
}

#[derive(Deserialize)]
struct ModrinthHashes {
    sha1: Option<String>,
}

#[derive(Deserialize)]
struct ModrinthDep {
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ManagedFilesManifest {
    #[serde(default)]
    mods: Vec<String>,
    #[serde(default)]
    shaders: Vec<String>,
    #[serde(default)]
    resourcepacks: Vec<String>,
}

async fn sync_managed_dir(dir: &Path, previous: &[String], active: &[String]) {
    let active_set: HashSet<String> = active.iter().map(|s| s.to_ascii_lowercase()).collect();
    for old in previous {
        if !active_set.contains(&old.to_ascii_lowercase()) {
            if let Some(safe) = sanitize_filename(old) {
                let target = dir.join(safe);
                if target.is_file() {
                    let _ = tokio::fs::remove_file(target).await;
                }
            }
        }
    }
}

async fn collect_modrinth_downloads(
    client: &reqwest::Client,
    mods_dir: &Path,
    mc_version: &str,
    loader: &Modloader,
    slugs: &[String],
) -> (Vec<DownloadItem>, Vec<String>) {
    let Some(loader_str) = loader.as_modrinth_loader() else {
        return (Vec::new(), Vec::new());
    };
    if slugs.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let loaders_param = format!("[\"{}\"]", loader_str);
    let versions_param = format!("[\"{}\"]", mc_version);

    let mut visited = HashSet::new();
    let mut seen_filenames = HashSet::new();
    let mut queue: Vec<String> = slugs.to_vec();
    let mut downloads = Vec::new();
    let mut active_files = Vec::new();

    while let Some(project_key) = queue.pop() {
        let normalized_key = project_key.trim().to_ascii_lowercase();
        if normalized_key.is_empty() || !visited.insert(normalized_key) {
            continue;
        }
        let url = format!(
            "https://api.modrinth.com/v2/project/{}/version",
            project_key
        );
        let Ok(resp) = client
            .get(&url)
            .query(&[
                ("loaders", loaders_param.as_str()),
                ("game_versions", versions_param.as_str()),
            ])
            .send()
            .await
        else {
            continue;
        };

        if !resp.status().is_success() {
            continue;
        }

        let Ok(versions) = resp.json::<Vec<ModrinthVersionResp>>().await else {
            continue;
        };
        let Some(best) = pick_best_modrinth_version(versions) else {
            continue;
        };

        for dep in best.dependencies {
            if dep.dependency_type == "required" {
                if let Some(pid) = dep.project_id {
                    if !visited.contains(&pid.to_ascii_lowercase()) {
                        queue.push(pid);
                    }
                }
            }
        }

        if let Some(file) = best.files.iter().find(|f| f.primary).or_else(|| best.files.first()) {
            if let Some(safe_name) = sanitize_filename(&file.filename) {
                if seen_filenames.insert(safe_name.to_ascii_lowercase()) {
                    active_files.push(safe_name.clone());
                    downloads.push(DownloadItem {
                        url: file.url.clone(),
                        dest: mods_dir.join(safe_name),
                        sha1: file.hashes.sha1.clone(),
                        sha256: None,
                        expected_size: file.size,
                    });
                }
            }
        }
    }

    (downloads, active_files)
}

async fn collect_modrinth_pack_downloads(
    client: &reqwest::Client,
    dest_dir: &Path,
    mc_version: &str,
    slugs: &[String],
) -> (Vec<DownloadItem>, Vec<String>) {
    if slugs.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let versions_param = format!("[\"{}\"]", mc_version);
    let mut downloads = Vec::new();
    let mut seen_filenames = HashSet::new();
    let mut active_files = Vec::new();

    for slug in slugs {
        let url = format!("https://api.modrinth.com/v2/project/{}/version", slug);
        let versions = match client
            .get(&url)
            .query(&[("game_versions", versions_param.as_str())])
            .send()
            .await
            .ok()
        {
            Some(resp) if resp.status().is_success() => resp
                .json::<Vec<ModrinthVersionResp>>()
                .await
                .unwrap_or_default(),
            _ => Vec::new(),
        };

        let best = if let Some(v) = pick_best_modrinth_version(versions) {
            Some(v)
        } else if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                resp.json::<Vec<ModrinthVersionResp>>()
                    .await
                    .ok()
                    .and_then(pick_best_modrinth_version)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(ver) = best {
            if let Some(file) = ver.files.iter().find(|f| f.primary).or_else(|| ver.files.first()) {
                if let Some(safe_name) = sanitize_filename(&file.filename) {
                    if seen_filenames.insert(safe_name.to_ascii_lowercase()) {
                        active_files.push(safe_name.clone());
                        downloads.push(DownloadItem {
                            url: file.url.clone(),
                            dest: dest_dir.join(safe_name),
                            sha1: file.hashes.sha1.clone(),
                            sha256: None,
                            expected_size: file.size,
                        });
                    }
                }
            }
        }
    }

    (downloads, active_files)
}

fn expand_argument_values(values: &[Value], vars: &HashMap<&str, String>) -> Vec<String> {
    let mut out = Vec::new();
    for val in values {
        match val {
            Value::String(s) => out.push(replace_vars(s, vars)),
            Value::Object(obj) => {
                let rules_ok = obj
                    .get("rules")
                    .and_then(|r| serde_json::from_value::<Vec<MojangRule>>(r.clone()).ok())
                    .map(|r| evaluate_rules(Some(&r)))
                    .unwrap_or(true);
                if !rules_ok {
                    continue;
                }
                if let Some(v) = obj.get("value") {
                    match v {
                        Value::String(s) => out.push(replace_vars(s, vars)),
                        Value::Array(arr) => {
                            for item in arr {
                                if let Value::String(s) = item {
                                    out.push(replace_vars(s, vars));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn replace_vars(template: &str, vars: &HashMap<&str, String>) -> String {
    let mut result = template.to_string();
    for (k, v) in vars {
        let token = format!("${{{}}}", k);
        if result.contains(&token) {
            result = result.replace(&token, v);
        }
    }
    result
}

/// Resolves, downloads (with local SHA-1 cache), installs Fabric/NeoForge/Forge if needed,
/// downloads Mods + Shaders + Resource Packs, extracts natives, provisions exact Java JRE,
/// and builds the complete command-line invocation ready to launch Minecraft.
pub async fn prepare_full_minecraft_launch<F>(
    client: &reqwest::Client,
    data_dir: &Path,
    profile: &LauncherProfile,
    account: &Account,
    settings: &LauncherSettings,
    cancel_flag: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    on_stage: F,
) -> Result<PreparedLaunch, String>
where
    F: Fn(&str, u8) + Send + Sync + 'static,
{
    let stage = std::sync::Arc::new(on_stage);
    stage("Resolviendo manifiesto oficial de Mojang...", 8);

    let instance_dir = crate::launcher::resolve_instance_dir(data_dir, &profile.id);
    let mods_dir = instance_dir.join("mods");
    let shaders_dir = instance_dir.join("shaderpacks");
    let resourcepacks_dir = instance_dir.join("resourcepacks");
    let natives_dir = instance_dir.join("natives");
    let libraries_dir = data_dir.join("libraries");
    let assets_dir = data_dir.join("assets");

    for dir in [&mods_dir, &shaders_dir, &resourcepacks_dir, &natives_dir] {
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|e| format!("Error creando carpeta {:?}: {}", dir, e))?;
    }

    // 1. Fetch Vanilla version metadata first so we know Mojang's exact required Java major version
    let vanilla = fetch_or_load_vanilla_json(client, data_dir, &profile.mc_version).await?;
    let required_java = vanilla
        .java_version
        .as_ref()
        .map(|j| j.major_version)
        .unwrap_or_else(|| required_java_for_mc(&profile.mc_version));

    // 2. Ensure exact compatible Java runtime (system or auto-downloaded Adoptium Temurin JRE)
    stage(
        &format!("Verificando runtime Java {}...", required_java),
        14,
    );
    let java_bin = ensure_java_runtime(
        client,
        data_dir,
        required_java,
        settings.selected_java_path.as_deref(),
    )
    .await?;

    // 3. Resolve Modloader overlay (Fabric, NeoForge, or Forge)
    let maybe_loader: Option<LoaderOverlayJson> = match profile.loader {
        Modloader::Fabric => {
            stage("Resolviendo cargador Fabric Meta...", 20);
            let pinned = profile
                .loader_version
                .as_deref()
                .filter(|v| *v != "0.16.10");
            Some(fetch_or_load_fabric_json(client, data_dir, &profile.mc_version, pinned).await?)
        }
        Modloader::NeoForge | Modloader::Forge => {
            let stage_ref = std::sync::Arc::clone(&stage);
            Some(
                install_or_load_forge_like_json(
                    client,
                    data_dir,
                    &java_bin,
                    &profile.mc_version,
                    &profile.loader,
                    &move |msg, pct| stage_ref(msg, pct),
                )
                .await?,
            )
        }
        Modloader::Vanilla => None,
    };

    // 4. Download asset index JSON
    stage("Sincronizando índice de recursos...", 28);
    let asset_index_path = assets_dir
        .join("indexes")
        .join(format!("{}.json", vanilla.asset_index.id));
    download_parallel(
        client,
        vec![DownloadItem {
            url: vanilla.asset_index.url.clone(),
            dest: asset_index_path.clone(),
            sha1: vanilla.asset_index.sha1.clone(),
            sha256: None,
            expected_size: None,
        }],
        4,
        cancel_flag.clone(),
        |_, _, _| {},
    )
    .await?;

    let asset_index_raw = tokio::fs::read_to_string(&asset_index_path)
        .await
        .map_err(|e| format!("Error leyendo asset index: {}", e))?;
    let asset_index: AssetIndexFile = serde_json::from_str(&asset_index_raw)
        .map_err(|e| format!("Asset index inválido: {}", e))?;

    // 5. Assemble unified download queue + deduplicated classpath
    let mut download_queue: Vec<DownloadItem> = Vec::new();
    let mut classpath_entries: Vec<PathBuf> = Vec::new();
    let mut seen_coords: HashSet<String> = HashSet::new();
    let mut legacy_native_jars: Vec<PathBuf> = Vec::new();

    // Loader libraries go FIRST so newer ASM/Mixin/Bootstrap overrides Vanilla duplicates
    if let Some(ref loader_json) = maybe_loader {
        let default_maven = match profile.loader {
            Modloader::Fabric => "https://maven.fabricmc.net",
            Modloader::NeoForge => "https://maven.neoforged.net/releases",
            Modloader::Forge => "https://maven.minecraftforge.net",
            Modloader::Vanilla => "https://libraries.minecraft.net",
        };

        for lib in &loader_json.libraries {
            if !evaluate_rules(lib.rules.as_deref()) {
                continue;
            }
            let dedup_key = maven_dedup_key(&lib.name);
            if !seen_coords.insert(dedup_key) {
                continue;
            }

            if let Some(ref dl) = lib.downloads {
                if let Some(ref artifact) = dl.artifact {
                    let rel = artifact
                        .path
                        .clone()
                        .or_else(|| maven_coord_to_relpath(&lib.name))
                        .unwrap_or_default();
                    if !rel.is_empty() {
                        let dest = libraries_dir.join(&rel);
                        // Forge/NeoForge locally patched JARs intentionally have empty URLs
                        if !artifact.url.is_empty() {
                            download_queue.push(DownloadItem {
                                url: artifact.url.clone(),
                                dest: dest.clone(),
                                sha1: artifact.sha1.clone(),
                                sha256: None,
                                expected_size: artifact.size,
                            });
                        }
                        classpath_entries.push(dest);
                    }
                    continue;
                }
            }

            if let Some(rel) = maven_coord_to_relpath(&lib.name) {
                let base = lib
                    .url
                    .as_deref()
                    .unwrap_or(default_maven)
                    .trim_end_matches('/');
                let dest = libraries_dir.join(&rel);
                if !dest.exists() {
                    download_queue.push(DownloadItem {
                        url: format!("{}/{}", base, rel),
                        dest: dest.clone(),
                        sha1: None,
                        sha256: None,
                        expected_size: None,
                    });
                }
                classpath_entries.push(dest);
            }
        }
    }

    // Vanilla libraries (filtered by OS rules)
    let host_os = current_mojang_os();
    for lib in &vanilla.libraries {
        if !evaluate_rules(lib.rules.as_deref()) {
            continue;
        }
        let dedup_key = maven_dedup_key(&lib.name);

        if let Some(ref dl) = lib.downloads {
            if let Some(ref artifact) = dl.artifact {
                if seen_coords.insert(dedup_key) {
                    let rel = artifact
                        .path
                        .clone()
                        .or_else(|| maven_coord_to_relpath(&lib.name))
                        .unwrap_or_default();
                    if !rel.is_empty() {
                        let dest = libraries_dir.join(&rel);
                        download_queue.push(DownloadItem {
                            url: artifact.url.clone(),
                            dest: dest.clone(),
                            sha1: artifact.sha1.clone(),
                            sha256: None,
                            expected_size: artifact.size,
                        });
                        classpath_entries.push(dest);
                    }
                }
            }

            // Legacy 1.8 - 1.18 classifier natives
            if let (Some(natives_map), Some(classifiers)) = (&lib.natives, &dl.classifiers) {
                if let Some(classifier_tpl) = natives_map.get(host_os) {
                    let arch_bits = if cfg!(target_pointer_width = "64") {
                        "64"
                    } else {
                        "32"
                    };
                    let classifier_key = classifier_tpl.replace("${arch}", arch_bits);
                    if let Some(nat_art) = classifiers.get(&classifier_key) {
                        let rel = nat_art
                            .path
                            .clone()
                            .unwrap_or_else(|| format!("natives/{}-{}.jar", vanilla.id, classifier_key));
                        let dest = libraries_dir.join(rel);
                        download_queue.push(DownloadItem {
                            url: nat_art.url.clone(),
                            dest: dest.clone(),
                            sha1: nat_art.sha1.clone(),
                            sha256: None,
                            expected_size: nat_art.size,
                        });
                        legacy_native_jars.push(dest);
                    }
                }
            }
        } else if seen_coords.insert(dedup_key) {
            if let Some(rel) = maven_coord_to_relpath(&lib.name) {
                let base = lib
                    .url
                    .as_deref()
                    .unwrap_or("https://libraries.minecraft.net")
                    .trim_end_matches('/');
                let dest = libraries_dir.join(&rel);
                download_queue.push(DownloadItem {
                    url: format!("{}/{}", base, rel),
                    dest: dest.clone(),
                    sha1: None,
                    sha256: None,
                    expected_size: None,
                });
                classpath_entries.push(dest);
            }
        }
    }

    // Client JAR
    let client_jar_path = data_dir
        .join("versions")
        .join(&vanilla.id)
        .join(format!("{}.jar", vanilla.id));
    download_queue.push(DownloadItem {
        url: vanilla.downloads.client.url.clone(),
        dest: client_jar_path.clone(),
        sha1: vanilla.downloads.client.sha1.clone(),
        sha256: None,
        expected_size: vanilla.downloads.client.size,
    });
    classpath_entries.push(client_jar_path);

    // Asset objects (deduplicated by hash, fast size check skips re-hashing 3,500+ files)
    let mut seen_hashes = HashSet::new();
    for obj in asset_index.objects.values() {
        if !seen_hashes.insert(obj.hash.clone()) {
            continue;
        }
        if obj.hash.len() < 2 || !obj.hash.is_ascii() {
            continue;
        }
        let prefix = &obj.hash[..2];
        let dest = assets_dir.join("objects").join(prefix).join(&obj.hash);
        download_queue.push(DownloadItem {
            url: format!(
                "https://resources.download.minecraft.net/{}/{}",
                prefix, obj.hash
            ),
            dest,
            sha1: Some(obj.hash.clone()),
            sha256: None,
            expected_size: obj.size,
        });
    }

    // Modrinth Mods, Shaders & Resource Packs + safe cleanup of removed managed files
    let manifest_path = instance_dir.join(".amora-installed.json");
    let prev_manifest: ManagedFilesManifest = tokio::fs::read_to_string(&manifest_path)
        .await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut next_manifest = ManagedFilesManifest::default();

    if profile.loader != Modloader::Vanilla && !profile.installed_mods.is_empty() {
        stage("Resolviendo mods y dependencias en Modrinth...", 32);
        let (mod_items, active_mods) = collect_modrinth_downloads(
            client,
            &mods_dir,
            &profile.mc_version,
            &profile.loader,
            &profile.installed_mods,
        )
        .await;
        next_manifest.mods = active_mods;
        download_queue.extend(mod_items);
    }

    if !profile.installed_shaders.is_empty() {
        stage("Resolviendo shaders desde Modrinth...", 34);
        let (shader_items, active_shaders) = collect_modrinth_pack_downloads(
            client,
            &shaders_dir,
            &profile.mc_version,
            &profile.installed_shaders,
        )
        .await;
        next_manifest.shaders = active_shaders;
        download_queue.extend(shader_items);
    }

    if !profile.installed_resourcepacks.is_empty() {
        stage("Resolviendo resource packs desde Modrinth...", 36);
        let (rp_items, active_rps) = collect_modrinth_pack_downloads(
            client,
            &resourcepacks_dir,
            &profile.mc_version,
            &profile.installed_resourcepacks,
        )
        .await;
        next_manifest.resourcepacks = active_rps;
        download_queue.extend(rp_items);
    }

    sync_managed_dir(&mods_dir, &prev_manifest.mods, &next_manifest.mods).await;
    sync_managed_dir(&shaders_dir, &prev_manifest.shaders, &next_manifest.shaders).await;
    sync_managed_dir(
        &resourcepacks_dir,
        &prev_manifest.resourcepacks,
        &next_manifest.resourcepacks,
    )
    .await;
    if let Ok(serialized) = serde_json::to_string_pretty(&next_manifest) {
        let _ = tokio::fs::write(&manifest_path, serialized).await;
    }

    // 6. Execute parallel download batch with real MB/s speed and cancellation
    stage("Verificando caché y descargando archivos en paralelo...", 38);
    let stage_for_dl = std::sync::Arc::clone(&stage);
    let dl_stats = download_parallel(
        client,
        download_queue,
        usize::from(settings.concurrent_downloads),
        cancel_flag,
        move |done, total, mb_s| {
            if total > 0 {
                let pct = 38 + ((done * 50) / total).min(50) as u8;
                let msg = if mb_s >= 0.05 {
                    format!(
                        "Descargando recursos ({}/{} · {:.1} MB/s)...",
                        done, total, mb_s
                    )
                } else {
                    format!("Descargando recursos ({}/{})...", done, total)
                };
                stage_for_dl(&msg, pct);
            }
        },
    )
    .await?;

    // 7. Extract legacy natives if present
    if !legacy_native_jars.is_empty() {
        stage("Extrayendo librerías gráficas nativas...", 90);
        let nat_dir_clone = natives_dir.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            for jar in legacy_native_jars {
                extract_natives_jar(&jar, &nat_dir_clone)?;
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("Error en tarea de nativos: {}", e))??;
    }

    // 8. Build final JVM + MainClass + Game arguments
    stage("Construyendo comando JVM optimizado...", 95);
    let cp_sep = if cfg!(target_os = "windows") { ";" } else { ":" };
    let classpath_str = classpath_entries
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(cp_sep);

    let version_name = maybe_loader
        .as_ref()
        .map(|f| f.id.clone())
        .unwrap_or_else(|| vanilla.id.clone());
    let main_class = maybe_loader
        .as_ref()
        .map(|f| f.main_class.clone())
        .unwrap_or_else(|| vanilla.main_class.clone());

    let mut vars = HashMap::new();
    vars.insert("auth_player_name", account.username.clone());
    vars.insert("version_name", version_name);
    vars.insert("game_directory", instance_dir.to_string_lossy().to_string());
    vars.insert("assets_root", assets_dir.to_string_lossy().to_string());
    vars.insert("game_assets", assets_dir.to_string_lossy().to_string());
    vars.insert("assets_index_name", vanilla.asset_index.id.clone());
    vars.insert("auth_uuid", account.uuid.clone());
    vars.insert(
        "auth_access_token",
        account.access_token.clone().unwrap_or_else(|| "0".to_string()),
    );
    vars.insert("clientid", "0".to_string());
    vars.insert(
        "auth_xuid",
        account.xuid.clone().unwrap_or_else(|| "0".to_string()),
    );
    vars.insert(
        "user_type",
        match account.kind {
            AccountKind::Microsoft => "msa".to_string(),
            AccountKind::Offline => "legacy".to_string(),
        },
    );
    vars.insert(
        "version_type",
        vanilla.version_type.clone().unwrap_or_else(|| "release".to_string()),
    );
    vars.insert("user_properties", "{}".to_string());
    vars.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    vars.insert("library_directory", libraries_dir.to_string_lossy().to_string());
    vars.insert("classpath_separator", cp_sep.to_string());
    vars.insert("launcher_name", "AmoraLauncher".to_string());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").to_string());
    vars.insert("classpath", classpath_str.clone());

    let java_major_guess = probe_java_major(Path::new(&java_bin)).unwrap_or(required_java);

    let mut full_args = build_optimized_jvm_flags(
        settings.allocated_ram_mb,
        java_major_guess,
        &profile.optimization,
        &settings.jvm_preset,
        &settings.custom_jvm_args,
    );

    if let Some(ref args_block) = vanilla.arguments {
        full_args.extend(expand_argument_values(&args_block.jvm, &vars));
    } else {
        if cfg!(target_os = "macos") {
            full_args.push("-XstartOnFirstThread".to_string());
        }
        full_args.push(format!(
            "-Djava.library.path={}",
            natives_dir.to_string_lossy()
        ));
        full_args.push("-cp".to_string());
        full_args.push(classpath_str);
    }

    if let Some(ref loader_json) = maybe_loader {
        if let Some(ref loader_args) = loader_json.arguments {
            full_args.extend(expand_argument_values(&loader_args.jvm, &vars));
        }
    }

    full_args.push(main_class);

    if let Some(ref args_block) = vanilla.arguments {
        full_args.extend(expand_argument_values(&args_block.game, &vars));
    } else if let Some(ref loader_mc_args) = maybe_loader
        .as_ref()
        .and_then(|l| l.minecraft_arguments.as_ref())
    {
        for token in loader_mc_args.split_whitespace() {
            full_args.push(replace_vars(token, &vars));
        }
    } else if let Some(ref legacy_str) = vanilla.minecraft_arguments {
        for token in legacy_str.split_whitespace() {
            full_args.push(replace_vars(token, &vars));
        }
    }

    if let Some(ref loader_json) = maybe_loader {
        if let Some(ref loader_args) = loader_json.arguments {
            full_args.extend(expand_argument_values(&loader_args.game, &vars));
        }
    }

    Ok(PreparedLaunch {
        java_bin,
        full_args,
        instance_dir,
        downloaded_files: dl_stats.downloaded,
        cached_files: dl_stats.cached,
        hide_on_launch: settings.hide_on_launch,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_maven_coordinates_with_and_without_classifier() {
        assert_eq!(
            maven_coord_to_relpath("net.fabricmc:fabric-loader:0.16.10").as_deref(),
            Some("net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar")
        );
        assert_eq!(
            maven_coord_to_relpath("org.lwjgl:lwjgl:3.3.3:natives-linux").as_deref(),
            Some("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar")
        );
    }

    #[test]
    fn computes_neoforge_prefixes_across_version_schemes() {
        assert_eq!(neoforge_prefix_for_mc("1.21.4"), "21.4.");
        assert_eq!(neoforge_prefix_for_mc("1.21"), "21.0.");
        assert_eq!(neoforge_prefix_for_mc("26.3"), "26.3.");
    }

    #[test]
    fn deduplicates_maven_group_and_artifact_ignoring_version() {
        assert_eq!(
            maven_dedup_key("org.ow2.asm:asm:9.7.1"),
            maven_dedup_key("org.ow2.asm:asm:9.6")
        );
        assert_ne!(
            maven_dedup_key("org.lwjgl:lwjgl:3.3.3"),
            maven_dedup_key("org.lwjgl:lwjgl:3.3.3:natives-linux")
        );
    }

    #[test]
    fn skips_feature_gated_demo_rules() {
        let mut features = HashMap::new();
        features.insert("is_demo_user".to_string(), true);
        let rules = vec![MojangRule {
            action: "allow".to_string(),
            os: None,
            features: Some(features),
        }];
        assert!(!evaluate_rules(Some(&rules)));
    }
}
