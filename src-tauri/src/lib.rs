pub mod auth;
pub mod crash;
pub mod discord;
pub mod downloader;
pub mod launcher;
pub mod local_skins;
pub mod media;
pub mod minecraft;
pub mod models;
pub mod mrpack;
pub mod security;
pub mod system;
pub mod updater;
pub mod versions;

use auth::{
    complete_microsoft_device_login, create_offline_account, refresh_microsoft_account_if_needed,
    request_microsoft_device_code,
};
use launcher::{build_launch_preview, run_launch_pipeline, AppState, PersistedState};
use media::{create_world_backup, list_screenshots, list_worlds, open_instance_folder};
use models::{
    Account, BackupResult, DeviceCodePrompt, JavaRuntime, LaunchPreview, LauncherProfile,
    LauncherSettings, McVersionEntry, Modloader, ModrinthMod, ScreenshotEntry, SystemTelemetry,
    UpdateInfo, WorldEntry,
};
use system::collect_system_telemetry;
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
fn scan_java_runtimes(state: State<'_, AppState>) -> Vec<JavaRuntime> {
    state.rescan_java_runtimes()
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
    state: State<'_, AppState>,
) -> Result<Vec<ModrinthMod>, String> {
    let client = state.http.clone();
    let ptype = project_type.as_deref().unwrap_or("mod");
    Ok(search_modrinth_projects(&client, &query, &mc_version, &loader, ptype).await)
}

#[tauri::command]
fn set_offline_account(username: String, state: State<'_, AppState>) -> Result<Account, String> {
    let account = create_offline_account(&username)?;
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error actualizando cuenta".to_string())?;
        guard.active_account = account.clone();
    }
    state.save()?;
    Ok(account)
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
    state: State<'_, AppState>,
) -> Result<Account, String> {
    let client = state.http.clone();
    let account =
        complete_microsoft_device_login(&client, &client_id, &device_code, interval).await?;
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error guardando cuenta Microsoft".to_string())?;
        guard.active_account = account.clone();
    }
    state.save()?;
    Ok(account)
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
            guard.active_account = updated.clone();
        }
        state.save()?;
        return Ok(updated);
    }
    if let Some(updated) = crate::auth::refresh_yggdrasil_account_if_needed(&current).await? {
        {
            let mut guard = state
                .inner
                .lock()
                .map_err(|_| "Error guardando sesión AmoraSkins renovada".to_string())?;
            guard.active_account = updated.clone();
        }
        state.save()?;
        return Ok(updated);
    }
    Ok(current)
}

#[tauri::command]
async fn login_yggdrasil(
    server_url: String,
    username: String,
    password: String,
    state: State<'_, AppState>,
) -> Result<Account, String> {
    let account = crate::auth::login_yggdrasil_account(&server_url, &username, &password).await?;
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error guardando cuenta AmoraSkins".to_string())?;
        guard.active_account = account.clone();
    }
    state.save()?;
    Ok(account)
}

#[tauri::command]
fn save_settings(
    settings: LauncherSettings,
    state: State<'_, AppState>,
) -> Result<LauncherSettings, String> {
    let discord_on = settings.discord_rpc;
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error actualizando ajustes".to_string())?;
        guard.settings = settings.clone();
    }
    state.save()?;
    state.discord.set_enabled(discord_on);
    Ok(settings)
}

#[tauri::command]
fn upsert_profile(
    profile: LauncherProfile,
    set_active: bool,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    security::validate_safe_id(&profile.id)?;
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
fn preview_launch_command(
    profile_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<LaunchPreview, String> {
    let runtimes = state.cached_java_runtimes();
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
        .ok_or_else(|| "No hay perfiles configurados".to_string())?;

    Ok(build_launch_preview(
        &state.data_dir,
        profile,
        &guard.active_account,
        &guard.settings,
        &runtimes,
    ))
}

#[tauri::command]
async fn launch_profile(
    profile_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LaunchPreview, String> {
    let runtimes = state.cached_java_runtimes();
    let (preview, profile, account, settings) = {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error leyendo estado".to_string())?;
        let target_id = profile_id.unwrap_or_else(|| guard.active_profile_id.clone());
        let idx = guard
            .profiles
            .iter()
            .position(|p| p.id == target_id)
            .unwrap_or(0);

        guard.profiles[idx].last_played = Some("Hace un momento".to_string());
        let profile = guard.profiles[idx].clone();
        let account = guard.active_account.clone();
        let settings = guard.settings.clone();
        let preview = build_launch_preview(&state.data_dir, &profile, &account, &settings, &runtimes);
        (preview, profile, account, settings)
    };
    let _ = state.save();

    let http = state.http.clone();
    let data_dir = state.data_dir.clone();

    tokio::spawn(async move {
        run_launch_pipeline(app, http, data_dir, profile, account, settings).await;
    });

    Ok(preview)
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

#[tauri::command]
async fn list_instance_worlds(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<WorldEntry>, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || list_worlds(&data_dir, &profile_id))
        .await
        .map_err(|e| format!("Error listando mundos: {}", e))
}

#[tauri::command]
async fn backup_instance_world(
    profile_id: String,
    world_name: String,
    state: State<'_, AppState>,
) -> Result<BackupResult, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || create_world_backup(&data_dir, &profile_id, &world_name))
        .await
        .map_err(|e| format!("Error creando backup: {}", e))?
}

#[tauri::command]
async fn list_instance_screenshots(
    profile_id: String,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<ScreenshotEntry>, String> {
    let data_dir = state.data_dir.clone();
    let cap = limit.unwrap_or(12);
    tokio::task::spawn_blocking(move || list_screenshots(&data_dir, &profile_id, cap))
        .await
        .map_err(|e| format!("Error cargando screenshots: {}", e))
}

#[tauri::command]
fn open_instance_subfolder(
    profile_id: String,
    subfolder: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    open_instance_folder(&state.data_dir, &profile_id, subfolder.as_deref())
}

#[tauri::command]
fn get_local_skin(state: State<'_, AppState>) -> local_skins::LocalSkinSummary {
    local_skins::get_local_skin_summary(&state.data_dir)
}

#[tauri::command]
fn save_local_skin(
    kind: String,
    png_base64: String,
    model: Option<String>,
    state: State<'_, AppState>,
) -> Result<local_skins::LocalSkinSummary, String> {
    local_skins::save_local_texture(&state.data_dir, &kind, &png_base64, model.as_deref())
}

#[tauri::command]
fn set_local_skin_model(
    model: String,
    state: State<'_, AppState>,
) -> Result<local_skins::LocalSkinSummary, String> {
    local_skins::set_local_skin_model(&state.data_dir, &model)
}

#[tauri::command]
fn clear_local_skin(
    kind: String,
    state: State<'_, AppState>,
) -> Result<local_skins::LocalSkinSummary, String> {
    local_skins::clear_local_texture(&state.data_dir, &kind)
}

#[tauri::command]
async fn import_skin_by_username(
    username: String,
    state: State<'_, AppState>,
) -> Result<local_skins::LocalSkinSummary, String> {
    let client = state.http.clone();
    let data_dir = state.data_dir.clone();
    local_skins::import_skin_from_username(&client, &data_dir, &username).await
}

#[tauri::command]
async fn import_skin_by_url(
    url: String,
    state: State<'_, AppState>,
) -> Result<local_skins::LocalSkinSummary, String> {
    let client = state.http.clone();
    let data_dir = state.data_dir.clone();
    local_skins::import_skin_from_url(&client, &data_dir, &url).await
}

#[tauri::command]
async fn import_cape_by_url(
    url: String,
    state: State<'_, AppState>,
) -> Result<local_skins::LocalSkinSummary, String> {
    let client = state.http.clone();
    let data_dir = state.data_dir.clone();
    local_skins::import_cape_from_url(&client, &data_dir, &url).await
}

#[tauri::command]
async fn import_mrpack(
    mrpack_base64: String,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let client = state.http.clone();
    let data_dir = state.data_dir.clone();
    let profile = mrpack::import_mrpack_archive(&client, &data_dir, &mrpack_base64).await?;
    let snapshot = {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "Error guardando instancia .mrpack".to_string())?;
        guard.active_profile_id = profile.id.clone();
        guard.profiles.insert(0, profile);
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
async fn export_mrpack(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let profile = {
        let guard = state
            .inner
            .lock()
            .map_err(|_| "Error leyendo perfil".to_string())?;
        guard
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| "Perfil no encontrado".to_string())?
    };
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || mrpack::export_profile_mrpack(&data_dir, &profile))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn update_installed_mods(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let profile = {
        let guard = state
            .inner
            .lock()
            .map_err(|_| "Error leyendo perfil".to_string())?;
        guard
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| "Perfil no encontrado".to_string())?
    };
    let client = state.http.clone();
    let data_dir = state.data_dir.clone();
    mrpack::update_profile_mods(&client, &data_dir, &profile).await
}

#[tauri::command]
async fn import_vanilla_minecraft(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    security::validate_safe_id(&profile_id)?;
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || mrpack::import_official_minecraft(&data_dir, &profile_id))
        .await
        .map_err(|e| e.to_string())?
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
            start_microsoft_login,
            complete_microsoft_login,
            refresh_account_session,
            login_yggdrasil,
            save_settings,
            upsert_profile,
            select_active_profile,
            preview_launch_command,
            launch_profile,
            check_for_updates,
            install_update,
            list_instance_worlds,
            backup_instance_world,
            list_instance_screenshots,
            open_instance_subfolder,
            get_local_skin,
            save_local_skin,
            set_local_skin_model,
            clear_local_skin,
            import_skin_by_username,
            import_skin_by_url,
            import_cape_by_url,
            import_mrpack,
            export_mrpack,
            update_installed_mods,
            import_vanilla_minecraft
        ])
        .run(tauri::generate_context!())
        .expect("error while running AmoraLauncher");
}
