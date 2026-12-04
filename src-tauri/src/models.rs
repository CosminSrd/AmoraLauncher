use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Modloader {
    Fabric,
    Vanilla,
    NeoForge,
    Forge,
}

impl Modloader {
    pub fn as_modrinth_loader(&self) -> &'static str {
        match self {
            Modloader::Fabric => "fabric",
            Modloader::Vanilla => "fabric",
            Modloader::NeoForge => "neoforge",
            Modloader::Forge => "forge",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OptimizationPreset {
    /// Generational ZGC / tuned G1GC + full Sodium/Lithium/FerriteCore stack
    Turbo,
    /// Balanced FPS & render fidelity
    Balanced,
    /// Minimum memory footprint for 4-8 GB RAM machines
    LowResource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherProfile {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub loader: Modloader,
    pub loader_version: Option<String>,
    pub optimization: OptimizationPreset,
    pub bundle_perf_mods: bool,
    pub installed_mods: Vec<String>,
    #[serde(default)]
    pub installed_shaders: Vec<String>,
    #[serde(default)]
    pub installed_resourcepacks: Vec<String>,
    #[serde(default)]
    pub quick_play_server: Option<String>,
    pub last_played: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    Offline,
    Microsoft,
    Yggdrasil,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub username: String,
    pub uuid: String,
    pub kind: AccountKind,
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub ms_client_id: Option<String>,
    #[serde(default)]
    pub yggdrasil_url: Option<String>,
    #[serde(default)]
    pub client_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCodePrompt {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
    pub configured: bool,
    pub client_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaRuntime {
    pub path: String,
    pub version: String,
    pub major: u32,
    pub vendor: String,
    pub is_64bit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemTelemetry {
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub recommended_ram_mb: u64,
    pub launcher_ram_mb: u64,
    pub cpu_cores: usize,
    pub os_name: String,
    pub arch: String,
}

fn default_true() -> bool {
    true
}

fn default_accent() -> String {
    "emerald".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSettings {
    pub allocated_ram_mb: u64,
    pub jvm_preset: String,
    pub custom_jvm_args: String,
    pub selected_java_path: Option<String>,
    #[serde(default = "default_true")]
    pub hide_on_launch: bool,
    #[serde(default = "default_true")]
    pub discord_rpc: bool,
    #[serde(default)]
    pub close_on_launch: bool,
    pub show_snapshots: bool,
    pub concurrent_downloads: u8,
    #[serde(default = "default_accent")]
    pub accent_theme: String,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            allocated_ram_mb: 4096,
            jvm_preset: "auto_optimized".to_string(),
            custom_jvm_args: String::new(),
            selected_java_path: None,
            hide_on_launch: true,
            discord_rpc: true,
            close_on_launch: false,
            show_snapshots: false,
            concurrent_downloads: 8,
            accent_theme: "emerald".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McVersionEntry {
    pub id: String,
    pub version_type: String,
    pub release_time: String,
    pub recommended_java: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModrinthMod {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub categories: Vec<String>,
    pub author: String,
    pub recommended_core: bool,
    #[serde(default)]
    pub project_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEvent {
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProgressEvent {
    pub stage: String,
    pub percent: u8,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPreview {
    pub executable: String,
    pub jvm_args: Vec<String>,
    pub game_args: Vec<String>,
    pub instance_dir: String,
    pub required_java_major: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: String,
    pub release_url: String,
    pub portable_url: Option<String>,
    pub portable_sha256: Option<String>,
    pub setup_url: Option<String>,
    pub setup_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashReport {
    pub title: String,
    pub summary: String,
    pub suggestion: String,
    pub exit_code: i32,
    pub suspect_line: Option<String>,
    pub report_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldEntry {
    pub name: String,
    pub size_mb: f64,
    pub last_modified: String,
    pub backup_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub file_name: String,
    pub full_path: String,
    pub size_mb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotEntry {
    pub file_name: String,
    pub full_path: String,
    pub size_kb: u64,
    pub taken_at: String,
    pub data_url: String,
}
