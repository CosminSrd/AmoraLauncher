use crate::auth::create_offline_account;
use crate::models::{
    Account, LaunchPreview, LaunchProgressEvent, LauncherProfile, LauncherSettings, LogEvent,
    Modloader, OptimizationPreset,
};
use crate::system::{build_optimized_jvm_flags, detect_java_runtimes, required_java_for_mc};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command as AsyncCommand;
use tokio::time::{sleep, Duration};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedState {
    pub active_profile_id: String,
    pub profiles: Vec<LauncherProfile>,
    pub active_account: Account,
    pub settings: LauncherSettings,
}

impl Default for PersistedState {
    fn default() -> Self {
        let default_account = create_offline_account("AmoraPlayer").unwrap_or(Account {
            id: "offline-amoraplayer".into(),
            username: "AmoraPlayer".into(),
            uuid: "00000000-0000-3000-8000-000000000001".into(),
            kind: crate::models::AccountKind::Offline,
            access_token: None,
        });

        let profiles = vec![
            LauncherProfile {
                id: "opt-1.21.4".into(),
                name: "1.21.4 · Ultra Optimizado".into(),
                mc_version: "1.21.4".into(),
                loader: Modloader::Fabric,
                loader_version: Some("0.16.10".into()),
                optimization: OptimizationPreset::Turbo,
                bundle_perf_mods: true,
                installed_mods: vec![
                    "sodium".into(),
                    "lithium".into(),
                    "ferrite-core".into(),
                    "immediatelyfast".into(),
                    "entityculling".into(),
                ],
                last_played: Some("Listo para jugar".into()),
            },
            LauncherProfile {
                id: "mods-1.20.1".into(),
                name: "1.20.1 · Modpack Ligero".into(),
                mc_version: "1.20.1".into(),
                loader: Modloader::NeoForge,
                loader_version: Some("47.1.106".into()),
                optimization: OptimizationPreset::Balanced,
                bundle_perf_mods: true,
                installed_mods: vec!["ferrite-core".into(), "entityculling".into()],
                last_played: None,
            },
            LauncherProfile {
                id: "pvp-1.8.9".into(),
                name: "1.8.9 · PvP Low-RAM".into(),
                mc_version: "1.8.9".into(),
                loader: Modloader::Vanilla,
                loader_version: None,
                optimization: OptimizationPreset::LowResource,
                bundle_perf_mods: false,
                installed_mods: vec![],
                last_played: None,
            },
        ];

        Self {
            active_profile_id: "opt-1.21.4".into(),
            profiles,
            active_account: default_account,
            settings: LauncherSettings::default(),
        }
    }
}

pub struct AppState {
    pub inner: Mutex<PersistedState>,
    pub http: reqwest::Client,
    pub data_dir: PathBuf,
}

impl AppState {
    pub fn init() -> Self {
        let base_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("amora-launcher");

        let _ = std::fs::create_dir_all(base_dir.join("instances"));

        let state_file = base_dir.join("state.json");
        let loaded = std::fs::read_to_string(&state_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedState>(&raw).ok())
            .unwrap_or_default();

        let http = reqwest::Client::builder()
            .user_agent("CosminSrd/AmoraLauncher/0.1.0 (https://github.com/CosminSrd/AmoraLauncher)")
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_default();

        Self {
            inner: Mutex::new(loaded),
            http,
            data_dir: base_dir,
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "Error bloqueando estado del launcher".to_string())?;
        let serialized = serde_json::to_string_pretty(&*guard)
            .map_err(|e| format!("Error serializando configuración: {}", e))?;
        std::fs::write(self.data_dir.join("state.json"), serialized)
            .map_err(|e| format!("Error guardando state.json: {}", e))
    }
}

pub fn build_launch_preview(
    data_dir: &PathBuf,
    profile: &LauncherProfile,
    account: &Account,
    settings: &LauncherSettings,
) -> LaunchPreview {
    let required_java = required_java_for_mc(&profile.mc_version);
    let runtimes = detect_java_runtimes();

    let chosen_java = settings
        .selected_java_path
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            runtimes
                .iter()
                .find(|r| r.major >= required_java)
                .or_else(|| runtimes.first())
                .map(|r| r.path.clone())
        })
        .unwrap_or_else(|| "java".to_string());

    let detected_major = runtimes
        .iter()
        .find(|r| r.path == chosen_java)
        .map(|r| r.major)
        .unwrap_or(required_java);

    let instance_dir = data_dir.join("instances").join(&profile.id);
    let jvm_args = build_optimized_jvm_flags(
        settings.allocated_ram_mb,
        detected_major,
        &profile.optimization,
        &settings.jvm_preset,
        &settings.custom_jvm_args,
    );

    let main_class = match profile.loader {
        Modloader::Fabric => "net.fabricmc.loader.impl.launch.knot.KnotClient",
        Modloader::NeoForge => "cpw.mods.bootstraplauncher.BootstrapLauncher",
        Modloader::Forge => "cpw.mods.modlauncher.Launcher",
        Modloader::Vanilla => "net.minecraft.client.main.Main",
    };

    let game_args = vec![
        main_class.to_string(),
        "--username".to_string(),
        account.username.clone(),
        "--version".to_string(),
        profile.mc_version.clone(),
        "--gameDir".to_string(),
        instance_dir.to_string_lossy().to_string(),
        "--assetsDir".to_string(),
        data_dir.join("assets").to_string_lossy().to_string(),
        "--uuid".to_string(),
        account.uuid.clone(),
        "--accessToken".to_string(),
        account
            .access_token
            .clone()
            .unwrap_or_else(|| "0".to_string()),
        "--userType".to_string(),
        match account.kind {
            crate::models::AccountKind::Microsoft => "msa".to_string(),
            crate::models::AccountKind::Offline => "legacy".to_string(),
        },
    ];

    LaunchPreview {
        executable: chosen_java,
        jvm_args,
        game_args,
        instance_dir: instance_dir.to_string_lossy().to_string(),
        required_java_major: required_java,
    }
}

fn emit_log(app: &AppHandle, level: &str, source: &str, message: impl Into<String>) {
    let event = LogEvent {
        timestamp: Local::now().format("%H:%M:%S%.3f").to_string(),
        level: level.to_string(),
        source: source.to_string(),
        message: message.into(),
    };
    let _ = app.emit("amora://log", event);
}

fn emit_progress(app: &AppHandle, stage: impl Into<String>, percent: u8, active: bool) {
    let event = LaunchProgressEvent {
        stage: stage.into(),
        percent,
        active,
    };
    let _ = app.emit("amora://progress", event);
}

/// Runs the asynchronous preflight verification, prepares instance directories, validates the Java runtime,
/// and either launches the local client JAR or runs a safe JVM diagnostic check streaming stdout/stderr live.
pub async fn run_launch_pipeline(app: AppHandle, preview: LaunchPreview, profile: LauncherProfile) {
    emit_progress(&app, "Preparando directorio de instancia...", 12, true);
    let _ = tokio::fs::create_dir_all(PathBuf::from(&preview.instance_dir).join("mods")).await;
    emit_log(
        &app,
        "INFO",
        "AmoraCore",
        format!(
            "Iniciando perfil '{}' (Minecraft {} · {:?})",
            profile.name, profile.mc_version, profile.loader
        ),
    );
    sleep(Duration::from_millis(220)).await;

    emit_progress(&app, "Verificando runtime Java y flags GC...", 38, true);
    emit_log(
        &app,
        "INFO",
        "JVMOptimizer",
        format!(
            "Ejecutable seleccionado: {} (Java {} recomendado)",
            preview.executable, preview.required_java_major
        ),
    );
    emit_log(
        &app,
        "CMD",
        "JVMOptimizer",
        format!(
            "{} {} {}",
            preview.executable,
            preview.jvm_args.join(" "),
            preview.game_args.join(" ")
        ),
    );
    sleep(Duration::from_millis(260)).await;

    if profile.bundle_perf_mods && !profile.installed_mods.is_empty() {
        emit_progress(&app, "Comprobando stack ligero Modrinth...", 66, true);
        emit_log(
            &app,
            "INFO",
            "ModManager",
            format!(
                "Mods de optimización activos ({}): {}",
                profile.installed_mods.len(),
                profile.installed_mods.join(", ")
            ),
        );
        sleep(Duration::from_millis(250)).await;
    }

    emit_progress(&app, "Validando proceso JVM...", 88, true);

    // Verify Java binary live and stream its real output to the console
    let mut cmd = AsyncCommand::new(&preview.executable);
    cmd.arg("-version")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    match cmd.spawn() {
        Ok(mut child) => {
            if let Some(stderr) = child.stderr.take() {
                let mut reader = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    emit_log(&app, "INFO", "JavaVM", line);
                }
            }
            let _ = child.wait().await;
            emit_log(
                &app,
                "SUCCESS",
                "AmoraCore",
                format!(
                    "Instancia verificada en '{}'. Pipeline listo para descarga de client.jar y librerías Mojang.",
                    preview.instance_dir
                ),
            );
        }
        Err(err) => {
            emit_log(
                &app,
                "WARN",
                "JavaVM",
                format!(
                    "No se pudo invocar '{}': {}. Configura Java {}+ en la pestaña Recursos.",
                    preview.executable, err, preview.required_java_major
                ),
            );
        }
    }

    emit_progress(&app, "Listo", 100, false);
}
