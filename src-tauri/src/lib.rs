pub mod auth;
pub mod crash;
pub mod downloader;
pub mod launcher;
pub mod minecraft;
pub mod models;
pub mod system;
pub mod updater;
pub mod versions;

use auth::{
    complete_microsoft_device_login, create_offline_account, refresh_microsoft_account_if_needed,
    request_microsoft_device_code,
};
use launcher::{
    build_launch_preview, resolve_instance_dir, run_launch_pipeline, upsert_saved_account,
    AppState, PersistedState,
};
use models::{
    Account, DeviceCodePrompt, JavaRuntime, LaunchPreview, LauncherProfile, LauncherSettings,
    McVersionEntry, Modloader, ModrinthMod, SystemTelemetry, UpdateInfo,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use system::{collect_system_telemetry, detect_java_runtimes};
use tauri::{AppHandle, State};
use updater::{apply_self_update, check_github_update};
use versions::{fetch_minecraft_versions, search_modrinth_projects};

#[tauri::command]
fn get_launcher_state(state: State<'_, AppState>) -> Result<PersistedState, String> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "No se pudo leer el estado interno".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
fn get_system_telemetry() -> SystemTelemetry {
    collect_system_telemetry()
}

#[tauri::command]
fn scan_java_runtimes() -> Vec<JavaRuntime> {
    detect_java_runtimes()
}

#[tauri::command]
async fn list_mc_versions(
    include_snapshots: bool,
    state: State<'_, AppState>,
) -> Result<Vec<McVersionEntry>, String> {
    let client = state.http.clone();
    Ok(fetch_minecraft_versions(&client, include_snapshots).await)
}

#[tauri::command]
async fn search_mods(
    query: String,
    mc_version: String,
    loader: Modloader,
    project_type: Option<String>,
    sort_index: Option<String>,
    offset: Option<u32>,
    state: State<'_, AppState>,
) -> Result<Vec<ModrinthMod>, String> {
    let client = state.http.clone();
    let ptype = project_type.as_deref().unwrap_or("mod");
    Ok(search_modrinth_projects(
        &client,
        &query,
        &mc_version,
        &loader,
        ptype,
        sort_index.as_deref(),
        offset,
    )
    .await)
}

#[tauri::command]
fn set_offline_account(username: String, state: State<'_, AppState>) -> Result<Account, String> {
    let account = create_offline_account(&username)?;
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error actualizando cuenta".to_string())?;
        upsert_saved_account(&mut guard, account.clone());
    }
    state.save()?;
    Ok(account)
}

#[tauri::command]
fn switch_account(account_id: String, state: State<'_, AppState>) -> Result<PersistedState, String> {
    let snapshot = {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error cambiando de cuenta".to_string())?;
        let target = guard
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .cloned()
            .ok_or_else(|| "Cuenta no encontrada.".to_string())?;
        guard.active_account = target;
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
fn remove_account(account_id: String, state: State<'_, AppState>) -> Result<PersistedState, String> {
    let snapshot = {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error eliminando cuenta".to_string())?;
        if guard.accounts.len() <= 1 {
            return Err("Debes mantener al menos una cuenta.".to_string());
        }
        guard.accounts.retain(|a| a.id != account_id);
        if guard.active_account.id == account_id {
            if let Some(first) = guard.accounts.first().cloned() {
                guard.active_account = first;
            }
        }
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
async fn start_microsoft_login(
    custom_client_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<DeviceCodePrompt, String> {
    let client = state.http.clone();
    request_microsoft_device_code(&client, custom_client_id.as_deref()).await
}

#[tauri::command]
async fn complete_microsoft_login(
    client_id: String,
    device_code: String,
    interval: u64,
    expires_in: Option<u64>,
    state: State<'_, AppState>,
) -> Result<Account, String> {
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        if let Ok(mut guard) = state.msa_cancel_flag.lock() {
            if let Some(prev) = guard.replace(Arc::clone(&cancel_flag)) {
                prev.store(true, Ordering::Relaxed);
            }
        }
    }

    let client = state.http.clone();
    let result = complete_microsoft_device_login(
        &client,
        &client_id,
        &device_code,
        interval,
        expires_in.unwrap_or(600),
        Some(Arc::clone(&cancel_flag)),
    )
    .await;

    if let Ok(mut guard) = state.msa_cancel_flag.lock() {
        *guard = None;
    }

    let account = result?;
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error guardando cuenta Microsoft".to_string())?;
        upsert_saved_account(&mut guard, account.clone());
    }
    state.save()?;
    Ok(account)
}

#[tauri::command]
fn cancel_microsoft_login(state: State<'_, AppState>) {
    if let Ok(mut guard) = state.msa_cancel_flag.lock() {
        if let Some(flag) = guard.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

#[tauri::command]
async fn refresh_account_session(state: State<'_, AppState>) -> Result<Account, String> {
    let current = {
        let guard = state
            .inner
            .lock()
            .map_err(|_| "Error leyendo cuenta".to_string())?;
        guard.active_account.clone()
    };
    let client = state.http.clone();
    if let Some(updated) = refresh_microsoft_account_if_needed(&client, &current).await? {
        {
            let mut guard = state
                .inner
                .lock()
                .map_err(|_| "Error guardando sesión renovada".to_string())?;
            upsert_saved_account(&mut guard, updated.clone());
        }
        state.save()?;
        return Ok(updated);
    }
    Ok(current)
}

#[tauri::command]
fn save_settings(
    settings: LauncherSettings,
    state: State<'_, AppState>,
) -> Result<LauncherSettings, String> {
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error actualizando ajustes".to_string())?;
        guard.settings = settings.clone();
    }
    state.save()?;
    Ok(settings)
}

#[tauri::command]
fn upsert_profile(
    profile: LauncherProfile,
    set_active: bool,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let snapshot = {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error guardando perfil".to_string())?;
        if let Some(existing) = guard.profiles.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile.clone();
        } else {
            guard.profiles.insert(0, profile.clone());
        }
        if set_active {
            guard.active_profile_id = profile.id;
        }
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
fn select_active_profile(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let snapshot = {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error cambiando perfil".to_string())?;
        if guard.profiles.iter().any(|p| p.id == profile_id) {
            guard.active_profile_id = profile_id;
        }
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
fn delete_profile(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let snapshot = {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error eliminando perfil".to_string())?;
        if guard.profiles.len() <= 1 {
            return Err("No puedes eliminar el último perfil.".to_string());
        }
        let before = guard.profiles.len();
        guard.profiles.retain(|p| p.id != profile_id);
        if guard.profiles.len() == before {
            return Err("Perfil no encontrado.".to_string());
        }
        if guard.active_profile_id == profile_id {
            if let Some(first) = guard.profiles.first() {
                guard.active_profile_id = first.id.clone();
            }
        }
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
fn duplicate_profile(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let snapshot = {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error duplicando perfil".to_string())?;
        let orig = guard
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| "Perfil no encontrado.".to_string())?;
        let new_id = format!(
            "{}-copy-{}",
            orig.id,
            chrono::Utc::now().timestamp() % 10000
        );
        let copy = LauncherProfile {
            id: new_id.clone(),
            name: format!("{} (Copia)", orig.name),
            last_played: None,
            ..orig
        };
        guard.profiles.insert(0, copy);
        guard.active_profile_id = new_id;
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
fn open_instance_dir(profile_id: String, state: State<'_, AppState>) -> Result<String, String> {
    let dir = resolve_instance_dir(&state.data_dir, &profile_id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo crear carpeta de instancia: {}", e))?;
    let path_str = dir.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(&path_str).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&path_str).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(&path_str).spawn();
    Ok(path_str)
}

#[tauri::command]
fn preview_launch_command(
    profile_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<LaunchPreview, String> {
    let (profile, account, settings) = {
        let guard = state
            .inner
            .lock()
            .map_err(|_| "Error leyendo estado".to_string())?;
        let target_id = profile_id.unwrap_or_else(|| guard.active_profile_id.clone());
        let profile = guard
            .profiles
            .iter()
            .find(|p| p.id == target_id)
            .or_else(|| guard.profiles.first())
            .cloned()
            .ok_or_else(|| "No hay perfiles configurados".to_string())?;
        (profile, guard.active_account.clone(), guard.settings.clone())
    };

    Ok(build_launch_preview(
        &state.data_dir,
        &profile,
        &account,
        &settings,
    ))
}

#[tauri::command]
async fn launch_profile(
    profile_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LaunchPreview, String> {
    if state
        .is_launching
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Ya hay un lanzamiento de Minecraft en curso.".to_string());
    }

    let snapshot_res = (|| {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error leyendo estado".to_string())?;
        if guard.profiles.is_empty() {
            return Err("No hay perfiles configurados.".to_string());
        }
        let target_id = profile_id.unwrap_or_else(|| guard.active_profile_id.clone());
        let idx = guard
            .profiles
            .iter()
            .position(|p| p.id == target_id)
            .ok_or_else(|| "Perfil no encontrado.".to_string())?;

        guard.profiles[idx].last_played = Some("Hace un momento".to_string());
        Ok((
            guard.profiles[idx].clone(),
            guard.active_account.clone(),
            guard.settings.clone(),
        ))
    })();

    let (profile, account, settings) = match snapshot_res {
        Ok(val) => val,
        Err(err) => {
            state.is_launching.store(false, Ordering::SeqCst);
            return Err(err);
        }
    };

    let _ = state.save();
    // Build preview outside the AppState mutex so java -version probes never stall other commands
    let preview = build_launch_preview(&state.data_dir, &profile, &account, &settings);

    let http = state.http.clone();
    let data_dir = state.data_dir.clone();
    let launch_flag = Arc::clone(&state.is_launching);
    let cancel_flag = Arc::clone(&state.launch_cancel_flag);
    let active_game_pid = Arc::clone(&state.active_game_pid);

    tokio::spawn(async move {
        run_launch_pipeline(
            app,
            http,
            data_dir,
            profile,
            account,
            settings,
            launch_flag,
            cancel_flag,
            active_game_pid,
        )
        .await;
    });

    Ok(preview)
}

#[tauri::command]
fn cancel_launch(state: State<'_, AppState>) {
    state.launch_cancel_flag.store(true, Ordering::SeqCst);
}

#[tauri::command]
fn kill_game(state: State<'_, AppState>) -> Result<(), String> {
    let pid = {
        let guard = state
            .active_game_pid
            .lock()
            .map_err(|_| "No se pudo consultar el proceso activo.".to_string())?;
        *guard
    };
    let Some(pid) = pid else {
        return Err("No hay ningún proceso de Minecraft en ejecución.".to_string());
    };

    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .status();

    #[cfg(not(target_os = "windows"))]
    let status = std::process::Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status();

    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err("No se pudo detener el proceso de Minecraft.".to_string()),
        Err(e) => Err(format!("Error intentando detener Minecraft: {}", e)),
    }
}

#[tauri::command]
async fn check_for_updates(state: State<'_, AppState>) -> Result<UpdateInfo, String> {
    let client = state.http.clone();
    check_github_update(&client).await
}

#[tauri::command]
async fn install_update(
    update_info: UpdateInfo,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let client = state.http.clone();
    apply_self_update(app, client, update_info).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            get_launcher_state,
            get_system_telemetry,
            scan_java_runtimes,
            list_mc_versions,
            search_mods,
            set_offline_account,
            switch_account,
            remove_account,
            start_microsoft_login,
            complete_microsoft_login,
            cancel_microsoft_login,
            refresh_account_session,
            save_settings,
            upsert_profile,
            select_active_profile,
            delete_profile,
            duplicate_profile,
            open_instance_dir,
            preview_launch_command,
            launch_profile,
            cancel_launch,
            kill_game,
            check_for_updates,
            install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running AmoraLauncher");
}
