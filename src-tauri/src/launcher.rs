use crate::auth::{create_offline_account, refresh_microsoft_account_if_needed};
use crate::crash::analyze_minecraft_crash_since;
use crate::minecraft::prepare_full_minecraft_launch;
use crate::models::{
    Account, LaunchPreview, LaunchProgressEvent, LauncherProfile, LauncherSettings, LogEvent,
    Modloader, OptimizationPreset,
};
use crate::system::{build_optimized_jvm_flags, detect_java_runtimes, required_java_for_mc};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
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
    #[serde(default)]
    pub accounts: Vec<Account>,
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
            xuid: None,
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
                last_played: None,
            },
        ];

        Self {
            active_profile_id: "opt-1.21.4".into(),
            profiles,
            accounts: vec![default_account.clone()],
            active_account: default_account,
            settings: LauncherSettings {
                close_on_launch: false,
                ..LauncherSettings::default()
            },
        }
    }
}

pub fn upsert_saved_account(state: &mut PersistedState, account: Account) {
    if let Some(existing) = state.accounts.iter_mut().find(|a| a.id == account.id) {
        *existing = account.clone();
    } else {
        state.accounts.insert(0, account.clone());
    }
    state.active_account = account;
}

pub fn sanitize_profile_id(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
        .collect();
    let trimmed = cleaned.trim_matches('.').to_string();
    if trimmed.is_empty() {
        "default-instance".to_string()
    } else {
        trimmed
    }
}

pub fn resolve_instance_dir(data_dir: &Path, profile_id: &str) -> PathBuf {
    data_dir.join("instances").join(sanitize_profile_id(profile_id))
}

pub struct AppState {
    pub inner: Mutex<PersistedState>,
    pub http: reqwest::Client,
    pub data_dir: PathBuf,
    pub is_launching: Arc<AtomicBool>,
    pub launch_cancel_flag: Arc<AtomicBool>,
    pub active_game_pid: Arc<Mutex<Option<u32>>>,
    pub msa_cancel_flag: Mutex<Option<Arc<AtomicBool>>>,
}

impl AppState {
    pub fn init() -> Self {
        crate::updater::cleanup_old_executable();

        let base_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("amora-launcher");

        let _ = std::fs::create_dir_all(base_dir.join("instances"));

        let state_file = base_dir.join("state.json");
        let mut loaded = match std::fs::read_to_string(&state_file) {
            Ok(raw) => match serde_json::from_str::<PersistedState>(&raw) {
                Ok(parsed) => parsed,
                Err(_) => {
                    let backup = base_dir.join("state.json.bak");
                    let _ = std::fs::copy(&state_file, backup);
                    PersistedState::default()
                }
            },
            Err(_) => PersistedState::default(),
        };

        if loaded.accounts.is_empty() {
            loaded.accounts.push(loaded.active_account.clone());
        } else if !loaded
            .accounts
            .iter()
            .any(|a| a.id == loaded.active_account.id)
        {
            loaded.accounts.insert(0, loaded.active_account.clone());
        }

        for prof in &mut loaded.profiles {
            if prof.loader_version.as_deref() == Some("0.16.10") {
                prof.loader_version = None;
            }
        }

        let http = reqwest::Client::builder()
            .user_agent("CosminSrd/AmoraLauncher/0.2.0 (https://github.com/CosminSrd/AmoraLauncher)")
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_default();

        Self {
            inner: Mutex::new(loaded),
            http,
            data_dir: base_dir,
            is_launching: Arc::new(AtomicBool::new(false)),
            launch_cancel_flag: Arc::new(AtomicBool::new(false)),
            active_game_pid: Arc::new(Mutex::new(None)),
            msa_cancel_flag: Mutex::new(None),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let serialized = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| "Error bloqueando estado del launcher".to_string())?;
            serde_json::to_string_pretty(&*guard)
                .map_err(|e| format!("Error serializando configuración: {}", e))?
        };
        let state_path = self.data_dir.join("state.json");
        let tmp_path = self.data_dir.join("state.json.tmp");
        std::fs::write(&tmp_path, serialized)
            .map_err(|e| format!("Error escribiendo state.json.tmp: {}", e))?;
        std::fs::rename(&tmp_path, &state_path)
            .map_err(|e| format!("Error guardando state.json: {}", e))
    }
}

pub fn build_launch_preview(
    data_dir: &Path,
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

    let instance_dir = resolve_instance_dir(data_dir, &profile.id);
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

    let redacted_token = if account.access_token.is_some() {
        "***".to_string()
    } else {
        "0".to_string()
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
        redacted_token,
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

struct LaunchFlagGuard {
    launch_flag: Arc<AtomicBool>,
    pid_slot: Arc<Mutex<Option<u32>>>,
}
impl Drop for LaunchFlagGuard {
    fn drop(&mut self) {
        self.launch_flag.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = self.pid_slot.lock() {
            *guard = None;
        }
    }
}

/// Runs the real asynchronous download + verification pipeline, refreshes Microsoft token if needed,
/// launches Minecraft, restores the window on exit, and runs the Spanish Crash Analyzer on non-zero exit.
pub async fn run_launch_pipeline(
    app: AppHandle,
    http: reqwest::Client,
    data_dir: PathBuf,
    profile: LauncherProfile,
    mut account: Account,
    settings: LauncherSettings,
    launch_flag: Arc<AtomicBool>,
    cancel_flag: Arc<AtomicBool>,
    active_game_pid: Arc<Mutex<Option<u32>>>,
) {
    let _guard = LaunchFlagGuard {
        launch_flag,
        pid_slot: Arc::clone(&active_game_pid),
    };
    cancel_flag.store(false, Ordering::SeqCst);

    // Silent Microsoft token refresh before launching
    match refresh_microsoft_account_if_needed(&http, &account).await {
        Ok(Some(refreshed)) => {
            emit_log(
                &app,
                "INFO",
                "Auth",
                format!(
                    "Token Microsoft renovado automáticamente para {}",
                    refreshed.username
                ),
            );
            account = refreshed.clone();
            if let Some(state) = app.try_state::<AppState>() {
                if let Ok(mut guard) = state.inner.lock() {
                    upsert_saved_account(&mut guard, refreshed);
                }
                let _ = state.save();
            }
        }
        Ok(None) => {}
        Err(err) => {
            emit_log(&app, "ERROR", "Auth", err.clone());
            emit_progress(&app, "Sesión Microsoft expirada", 0, false);
            return;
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
        Some(Arc::clone(&cancel_flag)),
        move |stage_msg, pct| {
            emit_progress(&app_for_stage, stage_msg, pct, true);
        },
    )
    .await;

    let prepared = match prepared_res {
        Ok(p) => p,
        Err(err) => {
            emit_log(
                &app,
                "ERROR",
                "Downloader",
                format!("Error preparando juego: {}", err),
            );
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

    let launch_started_at = SystemTime::now();

    match cmd.spawn() {
        Ok(mut child) => {
            if let Ok(mut pid_guard) = active_game_pid.lock() {
                *pid_guard = child.id();
            }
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
            let _ = app.emit("amora://game-running", true);

            if settings.close_on_launch {
                app.exit(0);
                return;
            }

            let captured_logs = Arc::new(Mutex::new(VecDeque::<String>::with_capacity(256)));

            let stdout_task = child.stdout.take().map(|stdout| {
                let app_out = app.clone();
                let buf = Arc::clone(&captured_logs);
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if let Ok(mut guard) = buf.lock() {
                            if guard.len() >= 600 {
                                guard.pop_front();
                            }
                            guard.push_back(line.clone());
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
                            if guard.len() >= 600 {
                                guard.pop_front();
                            }
                            guard.push_back(line.clone());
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
                }))
            } else {
                None
            };

            let wait_result = child.wait().await;
            let _ = app.emit("amora://game-running", false);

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

            emit_progress(&app, "Listo", 0, false);

            match wait_result {
                Ok(status) => {
                    let code = status.code().unwrap_or(0);
                    if !status.success() {
                        let snapshot: Vec<String> = captured_logs
                            .lock()
                            .map(|g| g.iter().cloned().collect())
                            .unwrap_or_default();
                        let report = analyze_minecraft_crash_since(
                            code,
                            &snapshot,
                            &prepared.instance_dir,
                            Some(launch_started_at),
                        );
                        emit_log(
                            &app,
                            "ERROR",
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
                        "ERROR",
                        "AmoraCore",
                        format!("Error esperando al proceso de Minecraft: {}", e),
                    );
                }
            }
        }
        Err(err) => {
            emit_log(
                &app,
                "ERROR",
                "JavaVM",
                format!("Fallo al ejecutar '{}': {}", prepared.java_bin, err),
            );
            emit_progress(&app, "Fallo al iniciar JVM", 0, false);
        }
    }
}
