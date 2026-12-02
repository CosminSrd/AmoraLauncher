use chrono::Utc;
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::Mutex;

/// Default public Discord Application ID for Minecraft Rich Presence (can be overridden via `AMORA_DISCORD_APP_ID`).
const DEFAULT_DISCORD_APP_ID: &str = "1163894511297761351";

pub struct DiscordRpcManager {
    client: Mutex<Option<DiscordIpcClient>>,
    enabled: Mutex<bool>,
}

impl DiscordRpcManager {
    pub fn new(initially_enabled: bool) -> Self {
        let mgr = Self {
            client: Mutex::new(None),
            enabled: Mutex::new(initially_enabled),
        };
        if initially_enabled {
            mgr.set_idle();
        }
        mgr
    }

    fn app_id() -> String {
        std::env::var("AMORA_DISCORD_APP_ID")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_DISCORD_APP_ID.to_string())
    }

    fn ensure_connected(slot: &mut Option<DiscordIpcClient>) -> bool {
        if slot.is_some() {
            return true;
        }
        let id = Self::app_id();
        if let Ok(mut ipc) = DiscordIpcClient::new(&id) {
            if ipc.connect().is_ok() {
                *slot = Some(ipc);
                return true;
            }
        }
        false
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut flag) = self.enabled.lock() {
            *flag = enabled;
        }
        if enabled {
            self.set_idle();
        } else {
            self.clear();
        }
    }

    pub fn set_idle(&self) {
        let is_enabled = self.enabled.lock().map(|g| *g).unwrap_or(false);
        if !is_enabled {
            return;
        }
        let Ok(mut slot) = self.client.lock() else {
            return;
        };
        if !Self::ensure_connected(&mut slot) {
            return;
        }
        if let Some(ref mut ipc) = *slot {
            let payload = activity::Activity::new()
                .state("Listo para jugar")
                .details("En AmoraLauncher");
            if ipc.set_activity(payload).is_err() {
                *slot = None;
            }
        }
    }

    pub fn set_playing(&self, mc_version: &str, loader_name: &str, profile_name: &str) {
        let is_enabled = self.enabled.lock().map(|g| *g).unwrap_or(false);
        if !is_enabled {
            return;
        }
        let Ok(mut slot) = self.client.lock() else {
            return;
        };
        if !Self::ensure_connected(&mut slot) {
            return;
        }
        if let Some(ref mut ipc) = *slot {
            let state_line = format!("Minecraft {} · {}", mc_version, loader_name);
            let details_line = format!("AmoraLauncher · {}", profile_name);
            let now_ts = Utc::now().timestamp();
            let payload = activity::Activity::new()
                .state(&state_line)
                .details(&details_line)
                .timestamps(activity::Timestamps::new().start(now_ts));
            if ipc.set_activity(payload).is_err() {
                *slot = None;
            }
        }
    }

    pub fn clear(&self) {
        if let Ok(mut slot) = self.client.lock() {
            if let Some(mut ipc) = slot.take() {
                let _ = ipc.clear_activity();
                let _ = ipc.close();
            }
        }
    }
}
