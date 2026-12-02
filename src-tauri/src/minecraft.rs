use crate::downloader::{
    download_parallel, ensure_java_runtime, extract_natives_jar, DownloadItem,
};
use crate::models::{Account, AccountKind, LauncherProfile, LauncherSettings, Modloader};
use crate::system::{build_optimized_jvm_flags, parse_java_major, required_java_for_mc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct PreparedLaunch {
    pub java_bin: String,
    pub full_args: Vec<String>,
    pub instance_dir: PathBuf,
    pub downloaded_files: usize,
    pub cached_files: usize,
    pub close_on_launch: bool,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FabricProfileJson {
    id: String,
    main_class: String,
    arguments: Option<MojangArguments>,
    libraries: Vec<FabricLibrary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FabricLibrary {
    name: String,
    url: Option<String>,
    sha1: Option<String>,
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
        // Feature-gated rules (demo mode, custom resolution, quickPlay) default to false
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
        }],
        2,
        |_, _| {},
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
) -> Result<FabricProfileJson, String> {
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
        if let Ok(parsed) = serde_json::from_str::<FabricProfileJson>(&raw) {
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
        }],
        2,
        |_, _| {},
    )
    .await?;

    let raw = tokio::fs::read_to_string(&cache_path)
        .await
        .map_err(|e| format!("Error leyendo perfil Fabric: {}", e))?;
    serde_json::from_str::<FabricProfileJson>(&raw)
        .map_err(|e| format!("Perfil JSON de Fabric inválido: {}", e))
}

#[derive(Deserialize)]
struct ModrinthVersionResp {
    files: Vec<ModrinthFile>,
    dependencies: Vec<ModrinthDep>,
}

#[derive(Deserialize)]
struct ModrinthFile {
    url: String,
    filename: String,
    primary: bool,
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

async fn collect_modrinth_downloads(
    client: &reqwest::Client,
    mods_dir: &Path,
    mc_version: &str,
    loader: &Modloader,
    slugs: &[String],
) -> Vec<DownloadItem> {
    if *loader == Modloader::Vanilla || slugs.is_empty() {
        return Vec::new();
    }

    let loader_str = loader.as_modrinth_loader();
    let loaders_param = format!("[\"{}\"]", loader_str);
    let versions_param = format!("[\"{}\"]", mc_version);

    let mut visited = HashSet::new();
    let mut queue: Vec<String> = slugs.to_vec();
    let mut downloads = Vec::new();

    while let Some(project_key) = queue.pop() {
        if !visited.insert(project_key.clone()) {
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

        let Ok(versions) = resp.json::<Vec<ModrinthVersionResp>>().await else {
            continue;
        };
        let Some(best) = versions.into_iter().next() else {
            continue;
        };

        for dep in best.dependencies {
            if dep.dependency_type == "required" {
                if let Some(pid) = dep.project_id {
                    if !visited.contains(&pid) {
                        queue.push(pid);
                    }
                }
            }
        }

        if let Some(file) = best.files.iter().find(|f| f.primary).or_else(|| best.files.first()) {
            downloads.push(DownloadItem {
                url: file.url.clone(),
                dest: mods_dir.join(&file.filename),
                sha1: file.hashes.sha1.clone(),
            });
        }
    }

    downloads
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

/// Resolves, downloads (with local SHA-1 cache), extracts natives, provisions Java if missing,
/// and builds the complete command-line invocation ready to launch Minecraft.
pub async fn prepare_full_minecraft_launch<F>(
    client: &reqwest::Client,
    data_dir: &Path,
    profile: &LauncherProfile,
    account: &Account,
    settings: &LauncherSettings,
    on_stage: F,
) -> Result<PreparedLaunch, String>
where
    F: Fn(&str, u8) + Send + Sync + 'static,
{
    let stage = std::sync::Arc::new(on_stage);
    stage("Resolviendo manifiesto oficial de Mojang...", 8);

    let instance_dir = data_dir.join("instances").join(&profile.id);
    let mods_dir = instance_dir.join("mods");
    let natives_dir = instance_dir.join("natives");
    let libraries_dir = data_dir.join("libraries");
    let assets_dir = data_dir.join("assets");

    tokio::fs::create_dir_all(&mods_dir)
        .await
        .map_err(|e| format!("Error creando carpeta de instancia: {}", e))?;
    tokio::fs::create_dir_all(&natives_dir)
        .await
        .map_err(|e| format!("Error creando carpeta natives: {}", e))?;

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

    // 3. Resolve latest stable Fabric Loader profile when Fabric is selected
    let maybe_fabric = if profile.loader == Modloader::Fabric {
        stage("Resolviendo cargador Fabric Meta...", 20);
        let pinned = profile
            .loader_version
            .as_deref()
            .filter(|v| *v != "0.16.10");
        Some(
            fetch_or_load_fabric_json(client, data_dir, &profile.mc_version, pinned).await?,
        )
    } else {
        None
    };

    // 3. Download asset index JSON
    stage("Sincronizando índice de recursos...", 26);
    let asset_index_path = assets_dir
        .join("indexes")
        .join(format!("{}.json", vanilla.asset_index.id));
    download_parallel(
        client,
        vec![DownloadItem {
            url: vanilla.asset_index.url.clone(),
            dest: asset_index_path.clone(),
            sha1: vanilla.asset_index.sha1.clone(),
        }],
        4,
        |_, _| {},
    )
    .await?;

    let asset_index_raw = tokio::fs::read_to_string(&asset_index_path)
        .await
        .map_err(|e| format!("Error leyendo asset index: {}", e))?;
    let asset_index: AssetIndexFile = serde_json::from_str(&asset_index_raw)
        .map_err(|e| format!("Asset index inválido: {}", e))?;

    // 4. Assemble unified download queue + deduplicated classpath
    let mut download_queue: Vec<DownloadItem> = Vec::new();
    let mut classpath_entries: Vec<PathBuf> = Vec::new();
    let mut seen_coords: HashSet<String> = HashSet::new();
    let mut legacy_native_jars: Vec<PathBuf> = Vec::new();

    // Loader libraries go FIRST so newer ASM/Mixin overrides Vanilla duplicates
    if let Some(ref fab) = maybe_fabric {
        for lib in &fab.libraries {
            let Some(rel) = maven_coord_to_relpath(&lib.name) else {
                continue;
            };
            seen_coords.insert(maven_dedup_key(&lib.name));
            let base = lib
                .url
                .as_deref()
                .unwrap_or("https://maven.fabricmc.net/")
                .trim_end_matches('/');
            let dest = libraries_dir.join(&rel);
            download_queue.push(DownloadItem {
                url: format!("{}/{}", base, rel),
                dest: dest.clone(),
                sha1: lib.sha1.clone(),
            });
            classpath_entries.push(dest);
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
    });
    classpath_entries.push(client_jar_path);

    // Asset objects (deduplicated by hash)
    let mut seen_hashes = HashSet::new();
    for obj in asset_index.objects.values() {
        if !seen_hashes.insert(obj.hash.clone()) {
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
        });
    }

    // Modrinth optimization & user mods
    if profile.loader != Modloader::Vanilla && !profile.installed_mods.is_empty() {
        stage("Resolviendo mods y dependencias en Modrinth...", 32);
        let mod_items = collect_modrinth_downloads(
            client,
            &mods_dir,
            &profile.mc_version,
            &profile.loader,
            &profile.installed_mods,
        )
        .await;
        download_queue.extend(mod_items);
    }

    // 5. Execute parallel download batch
    stage("Verificando caché y descargando archivos en paralelo...", 38);
    let stage_for_dl = std::sync::Arc::clone(&stage);
    let dl_stats = download_parallel(
        client,
        download_queue,
        usize::from(settings.concurrent_downloads),
        move |done, total| {
            if total > 0 {
                let pct = 38 + ((done * 50) / total).min(50) as u8;
                stage_for_dl(
                    &format!("Descargando recursos ({}/{})...", done, total),
                    pct,
                );
            }
        },
    )
    .await?;

    // 6. Extract legacy natives if present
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

    // 7. Build final JVM + MainClass + Game arguments
    stage("Construyendo comando JVM optimizado...", 95);
    let cp_sep = if cfg!(target_os = "windows") { ";" } else { ":" };
    let classpath_str = classpath_entries
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(cp_sep);

    let version_name = maybe_fabric
        .as_ref()
        .map(|f| f.id.clone())
        .unwrap_or_else(|| vanilla.id.clone());
    let main_class = maybe_fabric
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
    vars.insert("auth_xuid", "0".to_string());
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
    vars.insert("launcher_name", "AmoraLauncher".to_string());
    vars.insert("launcher_version", "0.1.0".to_string());
    vars.insert("classpath", classpath_str.clone());

    let java_major_guess = {
        let parsed = parse_java_major(&java_bin);
        if parsed > 0 {
            parsed
        } else {
            required_java
        }
    };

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

    if let Some(ref fab) = maybe_fabric {
        if let Some(ref fab_args) = fab.arguments {
            full_args.extend(expand_argument_values(&fab_args.jvm, &vars));
        }
    }

    full_args.push(main_class);

    if let Some(ref args_block) = vanilla.arguments {
        full_args.extend(expand_argument_values(&args_block.game, &vars));
    } else if let Some(ref legacy_str) = vanilla.minecraft_arguments {
        for token in legacy_str.split_whitespace() {
            full_args.push(replace_vars(token, &vars));
        }
    }

    if let Some(ref fab) = maybe_fabric {
        if let Some(ref fab_args) = fab.arguments {
            full_args.extend(expand_argument_values(&fab_args.game, &vars));
        }
    }

    Ok(PreparedLaunch {
        java_bin,
        full_args,
        instance_dir,
        downloaded_files: dl_stats.downloaded,
        cached_files: dl_stats.cached,
        close_on_launch: settings.close_on_launch,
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
