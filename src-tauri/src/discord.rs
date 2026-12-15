//! Discord Rich Presence для Fluffy.
//!
//! Подключается к локальному Discord-клиенту через IPC. Если Discord не запущен
//! или client_id пустой — функции возвращают ошибку, лаунчер продолжает работу.

use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::Mutex;

/// Client ID приложения Fluffy в Discord (General Information → Application ID).
/// Не секрет: он один для всех игроков.
const FLUFFY_CLIENT_ID: &str = "1581898486855499872";

/// Client ID приложения Discord, встроенный в лаунчер при сборке.
///
/// По умолчанию — приложение Fluffy. Можно переопределить сборкой:
/// `FLUFFY_DISCORD_CLIENT_ID=1234567890 cargo build --release`.
pub const DEFAULT_CLIENT_ID: &str = match option_env!("FLUFFY_DISCORD_CLIENT_ID") {
    Some(id) => id,
    None => FLUFFY_CLIENT_ID,
};

/// Встроенный ID, если он есть в этой сборке.
pub fn builtin_client_id() -> Option<String> {
    let id = DEFAULT_CLIENT_ID.trim();
    (!id.is_empty()).then(|| id.to_string())
}

/// ID для подключения: свой из настроек, иначе встроенный.
pub fn resolve_client_id(user: Option<&str>) -> Option<String> {
    user.map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(builtin_client_id)
}

pub struct DiscordClient {
    client: Mutex<DiscordIpcClient>,
}

impl DiscordClient {
    pub fn connect(client_id: &str) -> Result<Self, String> {
        let mut c = DiscordIpcClient::new(client_id);
        c.connect().map_err(|e| format!("Discord IPC: {e}"))?;
        Ok(Self {
            client: Mutex::new(c),
        })
    }

    pub fn set_activity(
        &self,
        details: &str,
        state: &str,
        start_ts: Option<i64>,
        instance_name: Option<&str>,
        server_ip: Option<&str>,
    ) -> Result<(), String> {
        let mut c = self.client.lock().unwrap_or_else(|p| p.into_inner());
        let state_text = if let Some(ip) = server_ip {
            format!("{state} • {ip}")
        } else {
            state.to_string()
        };
        // Картинка в статусе не обязательна: если её нет в приложении Discord,
        // отправляем статус без неё, чтобы он всё равно показывался.
        let build = |with_assets: bool| {
            let mut act = activity::Activity::new()
                .details(details)
                .state(&state_text);
            if let Some(ts) = start_ts {
                act = act.timestamps(activity::Timestamps::new().start(ts));
            }
            if with_assets {
                let mut assets = activity::Assets::new()
                    .large_image("fluffy")
                    .large_text("Fluffy Launcher");
                if let Some(name) = instance_name {
                    assets = assets.large_text(name);
                }
                act = act.assets(assets);
            }
            act
        };
        if c.set_activity(build(true)).is_err() {
            c.set_activity(build(false))
                .map_err(|e| format!("Discord set_activity: {e}"))?;
        }
        Ok(())
    }

    pub fn clear(&self) -> Result<(), String> {
        let mut c = self.client.lock().unwrap_or_else(|p| p.into_inner());
        c.clear_activity().map_err(|e| format!("Discord clear: {e}"))?;
        Ok(())
    }

    pub fn close(&self) {
        let mut c = self.client.lock().unwrap_or_else(|p| p.into_inner());
        let _ = c.close();
    }
}
