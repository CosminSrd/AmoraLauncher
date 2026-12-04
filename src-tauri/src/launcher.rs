use crate::auth::{
    create_offline_account, refresh_microsoft_account_if_needed,
    refresh_yggdrasil_account_if_needed,
};
use crate::crash::analyze_minecraft_crash;
use crate::minecraft::prepare_full_minecraft_launch;
use crate::models::{
    Account, LaunchPreview, LaunchProgressEvent, LauncherProfile, LauncherSettings, LogEvent,
    Modloader, OptimizationPreset,
};
use crate::system::{build_optimized_jvm_flags, detect_java_runtimes, required_java_for_mc};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command as AsyncCommand;
use tokio::time::Duration;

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
            refresh_token: None,
            expires_at: None,
            ms_client_id: None,
            yggdrasil_url: None,
            client_token: None,
        });

        let profiles = vec![
            LauncherProfile {
                id: "opt-1.21.4".into(),
                name: "1.21.4 · Ultra Optimizado".into(),
                mc_version: "1.21.4".into(),
                loader: Modloader::Fabric,
                loader_version: None,
                optimization: OptimizationPreset::Turbo,
                bundle_perf_mods: true,
                installed_mods: vec![
                    "sodium".into(),
                    "lithium".into(),
                    "ferrite-core".into(),
                    "immediatelyfast".into(),
                    "entityculling".into(),
                ],
                installed_shaders: vec![],
                installed_resourcepacks: vec![],
                quick_play_server: None,
                last_played: Some("Listo para jugar".into()),
            },
            LauncherProfile {
                id: "mods-1.20.1".into(),
                name: "1.20.1 · Modpack Ligero".into(),
                mc_version: "1.20.1".into(),
                loader: Modloader::Fabric,
                loader_version: None,
                optimization: OptimizationPreset::Balanced,
                bundle_perf_mods: true,
                installed_mods: vec!["sodium".into(), "ferrite-core".into(), "entityculling".into()],
                installed_shaders: vec![],
                installed_resourcepacks: vec![],
                quick_play_server: None,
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
                installed_shaders: vec![],
                installed_resourcepacks: vec![],
                quick_play_server: None,
                last_played: None,
            },
        ];

        Self {
            active_profile_id: "opt-1.21.4".into(),
            profiles,
            active_account: default_account,
            settings: LauncherSettings {
                close_on_launch: false,
                ..LauncherSettings::default()
            },
        }
    }
}

pub struct AppState {
    pub inner: Mutex<PersistedState>,
    pub http: reqwest::Client,
    pub data_dir: PathBuf,
    pub discord: crate::discord::DiscordRpcManager,
    pub java_cache: Mutex<Option<Vec<crate::models::JavaRuntime>>>,
}

impl AppState {
    pub fn init() -> Self {
        crate::updater::cleanup_old_executable();

        let base_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("amora-launcher");

        let _ = std::fs::create_dir_all(base_dir.join("instances"));

        let state_file = base_dir.join("state.json");
        let mut loaded = std::fs::read_to_string(&state_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedState>(&raw).ok())
            .unwrap_or_default();

        // Transparently decrypt Windows DPAPI protected Microsoft tokens on load
        loaded.active_account.access_token =
            crate::security::unprotect_secret(&loaded.active_account.access_token);
        loaded.active_account.refresh_token =
            crate::security::unprotect_secret(&loaded.active_account.refresh_token);

        for prof in &mut loaded.profiles {
            if prof.loader_version.as_deref() == Some("0.16.10") {
                prof.loader_version = None;
            }
        }

        let discord_enabled = loaded.settings.discord_rpc;

        let http = reqwest::Client::builder()
            .user_agent("CosminSrd/AmoraLauncher/0.2.2 (https://github.com/CosminSrd/AmoraLauncher)")
            .https_only(true)
            .tcp_nodelay(true)
            .pool_max_idle_per_host(12)
            .http2_adaptive_window(true)
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_default();

        Self {
            inner: Mutex::new(loaded),
            http,
            data_dir: base_dir,
            discord: crate::discord::DiscordRpcManager::new(discord_enabled),
            java_cache: Mutex::new(None),
        }
    }

    pub fn cached_java_runtimes(&self) -> Vec<crate::models::JavaRuntime> {
        if let Ok(guard) = self.java_cache.lock() {
            if let Some(ref cached) = *guard {
                return cached.clone();
            }
        }
        let fresh = detect_java_runtimes();
        if let Ok(mut guard) = self.java_cache.lock() {
            *guard = Some(fresh.clone());
        }
        fresh
    }

    pub fn rescan_java_runtimes(&self) -> Vec<crate::models::JavaRuntime> {
        let fresh = detect_java_runtimes();
        if let Ok(mut guard) = self.java_cache.lock() {
            *guard = Some(fresh.clone());
        }
        fresh
    }

    pub fn save(&self) -> Result<(), String> {
        let mut snapshot = self
            .inner
            .lock()
            .map_err(|_| "Error bloqueando estado del launcher".to_string())?
            .clone();

        // Encrypt sensitive OAuth tokens using Windows DPAPI before persisting to disk
        snapshot.active_account.access_token =
            crate::security::protect_secret(&snapshot.active_account.access_token);
        snapshot.active_account.refresh_token =
            crate::security::protect_secret(&snapshot.active_account.refresh_token);

        let serialized = serde_json::to_string_pretty(&snapshot)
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
    runtimes: &[crate::models::JavaRuntime],
) -> LaunchPreview {
    let required_java = required_java_for_mc(&profile.mc_version);

    let chosen_java = settings
        .selected_java_path
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            runtimes
                .iter()
                .find(|r| r.major == required_java)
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
    let mut jvm_args = build_optimized_jvm_flags(
        settings.allocated_ram_mb,
        detected_major,
        &profile.optimization,
        &settings.jvm_preset,
        &settings.custom_jvm_args,
    );

    if account.kind == crate::models::AccountKind::Yggdrasil {
        if let Some(ref ygg_url) = account.yggdrasil_url {
            let injector = data_dir.join("libraries").join("authlib-injector.jar");
            jvm_args.insert(
                0,
                format!("-javaagent:{}={}", injector.to_string_lossy(), ygg_url),
            );
        }
    }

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
            crate::models::AccountKind::Yggdrasil => "mojang".to_string(),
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

/// Runs the real asynchronous download + verification pipeline, refreshes Microsoft/Yggdrasil token if needed,
/// launches Minecraft, restores the window on exit, and runs the Spanish Crash Analyzer on non-zero exit.
pub async fn run_launch_pipeline(
    app: AppHandle,
    http: reqwest::Client,
    data_dir: PathBuf,
    profile: LauncherProfile,
    mut account: Account,
    settings: LauncherSettings,
) {
    // Silent Microsoft / AmoraSkins token refresh before launching
    if let Ok(Some(refreshed)) = refresh_microsoft_account_if_needed(&http, &account).await {
        emit_log(
            &app,
            "INFO",
            "Auth",
            format!("Token Microsoft renovado automáticamente para {}", refreshed.username),
        );
        account = refreshed.clone();
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(mut guard) = state.inner.lock() {
                guard.active_account = refreshed;
            }
            let _ = state.save();
        }
    } else if let Ok(Some(refreshed)) = refresh_yggdrasil_account_if_needed(&account).await {
        emit_log(
            &app,
            "INFO",
            "Auth",
            format!("Sesión AmoraSkins renovada automáticamente para {}", refreshed.username),
        );
        account = refreshed.clone();
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(mut guard) = state.inner.lock() {
                guard.active_account = refreshed;
            }
            let _ = state.save();
        }
    }

    emit_log(
        &app,
        "INFO",
        "AmoraCore",
        format!(
            "Preparando lanzamiento real de '{}' (Minecraft {} · {:?}) para {}",
            profile.name, profile.mc_version, profile.loader, account.username
        ),
    );

    let app_for_stage = app.clone();
    let prepared_res = prepare_full_minecraft_launch(
        &http,
        &data_dir,
        &profile,
        &account,
        &settings,
        move |stage_msg, pct| {
            emit_progress(&app_for_stage, stage_msg, pct, true);
        },
    )
    .await;

    let prepared = match prepared_res {
        Ok(p) => p,
        Err(err) => {
            emit_log(&app, "WARN", "Downloader", format!("Error preparando juego: {}", err));
            emit_progress(&app, "Error en descarga", 0, false);
            return;
        }
    };

    emit_log(
        &app,
        "SUCCESS",
        "Downloader",
        format!(
            "Recursos verificados: {} descargados nuevos, {} en caché local SHA-1.",
            prepared.downloaded_files, prepared.cached_files
        ),
    );

    emit_progress(&app, "Arrancando proceso Minecraft JVM...", 98, true);
    emit_log(
        &app,
        "CMD",
        "JVM",
        format!("{} ({} argumentos)", prepared.java_bin, prepared.full_args.len()),
    );

    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut std_cmd = std::process::Command::new(&prepared.java_bin);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std_cmd.creation_flags(0x08000000);
    }
    let mut cmd = AsyncCommand::from(std_cmd);
    cmd.args(&prepared.full_args)
        .current_dir(&prepared.instance_dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    match cmd.spawn() {
        Ok(mut child) => {
            emit_log(
                &app,
                "SUCCESS",
                "AmoraCore",
                format!(
                    "Proceso de Minecraft iniciado (PID {:?}) en {:?}",
                    child.id(),
                    prepared.instance_dir
                ),
            );
            emit_progress(&app, "Minecraft en ejecución", 100, false);

            if let Some(state) = app.try_state::<AppState>() {
                let loader_label = match profile.loader {
                    Modloader::Fabric => "Fabric",
                    Modloader::NeoForge => "NeoForge",
                    Modloader::Forge => "Forge",
                    Modloader::Vanilla => "Vanilla",
                };
                state
                    .discord
                    .set_playing(&profile.mc_version, loader_label, &profile.name);
            }

            let captured_logs = Arc::new(Mutex::new(Vec::<String>::with_capacity(256)));

            let stdout_task = child.stdout.take().map(|stdout| {
                let app_out = app.clone();
                let buf = Arc::clone(&captured_logs);
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if let Ok(mut guard) = buf.lock() {
                            if guard.len() > 600 {
                                guard.remove(0);
                            }
                            guard.push(line.clone());
                        }
                        emit_log(&app_out, "INFO", "Minecraft", line);
                    }
                })
            });

            let stderr_task = child.stderr.take().map(|stderr| {
                let app_err = app.clone();
                let buf = Arc::clone(&captured_logs);
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stderr).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if let Ok(mut guard) = buf.lock() {
                            if guard.len() > 600 {
                                guard.remove(0);
                            }
                            guard.push(line.clone());
                        }
                        emit_log(&app_err, "WARN", "MinecraftErr", line);
                    }
                })
            });

            let hide_handle = if prepared.hide_on_launch {
                let app_hide = app.clone();
                Some(tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    if let Some(win) = app_hide.get_webview_window("main") {
                        let _ = win.hide();
                    }
                    crate::security::trim_process_working_set();
                }))
            } else {
                None
            };

            let wait_result = child.wait().await;

            // Let stdout/stderr readers flush final lines before crash analysis
            if let Some(t) = stdout_task {
                let _ = tokio::time::timeout(Duration::from_millis(500), t).await;
            }
            if let Some(t) = stderr_task {
                let _ = tokio::time::timeout(Duration::from_millis(500), t).await;
            }

            if let Some(handle) = hide_handle {
                handle.abort();
            }

            if prepared.hide_on_launch {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_always_on_top(true);
                    let _ = win.set_focus();
                    let _ = win.set_always_on_top(false);
                }
            }

            if let Some(state) = app.try_state::<AppState>() {
                state.discord.set_idle();
            }

            emit_progress(&app, "Listo", 0, false);

            match wait_result {
                Ok(status) => {
                    let code = status.code().unwrap_or(0);
                    if !status.success() {
                        let snapshot = captured_logs
                            .lock()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        let report =
                            analyze_minecraft_crash(code, &snapshot, &prepared.instance_dir);
                        emit_log(
                            &app,
                            "WARN",
                            "CrashAnalyzer",
                            format!("{} — {}", report.title, report.suggestion),
                        );
                        let _ = app.emit("amora://crash", report);
                    } else {
                        emit_log(
                            &app,
                            "INFO",
                            "AmoraCore",
                            "Minecraft se cerró correctamente. Ventana del launcher restaurada.",
                        );
                    }
                }
                Err(e) => {
                    emit_log(
                        &app,
                        "WARN",
                        "AmoraCore",
                        format!("Error esperando al proceso de Minecraft: {}", e),
                    );
                }
            }
        }
        Err(err) => {
            emit_log(
                &app,
                "WARN",
                "JavaVM",
                format!("Fallo al ejecutar '{}': {}", prepared.java_bin, err),
            );
            emit_progress(&app, "Fallo al iniciar JVM", 0, false);
        }
    }
}
