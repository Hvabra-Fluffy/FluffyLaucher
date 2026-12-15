//! Локальное хранилище Fluffy: аккаунты, сборки (инстансы) и настройки.
//!
//! Пароли не сохраняются: для offline-входа достаточно ника.
//! Файл лежит в `%APPDATA%\Fluffy\fluffy.json` (через `AppState` из lighty).

use serde::{Deserialize, Serialize};

/// Характеристики ПК для автооптимизации.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcSpecs {
    pub cpu_cores: u32,
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub gpu_name: Option<String>,
}
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Аккаунт. Сейчас поддерживается только offline, поле `kind`
/// зарезервировано под будущий вход Microsoft.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub username: String,
    pub uuid: String,
    pub kind: String,
}

impl Default for Account {
    fn default() -> Self {
        Self {
            username: String::new(),
            uuid: String::new(),
            kind: "offline".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Идентификатор темы: "mono", "purple", … или "custom".
    pub theme: String,
    /// Цвет акцента для темы "custom" (hex, например #a855f7).
    pub accent_color: Option<String>,
    /// База для темы "custom": "dark" или "light".
    pub custom_mode: String,
    /// Ссылка на фоновое изображение (http(s) или data:image/...).
    pub background: Option<String>,
    /// Затемнение фона, 0..=90 %.
    pub background_dim: u8,
    /// Прозрачность панелей поверх своего фона, 0..=100 %.
    pub ui_transparency: u8,
    /// Затемнение цвета текста, 0..=100 %: 100 — чёрный текст (виден на светлом фото).
    pub text_darken: u8,
    /// Ключ API CurseForge (необязательно) для каталога модов.
    pub curseforge_api_key: Option<String>,
    /// Молча обновлять моды при запуске. Выключено = только предлагать.
    pub auto_update_mods: bool,
    /// Запускать лаунчер при старте Windows.
    #[serde(default)]
    pub autostart: bool,
    /// URL манифеста автообновления (Tauri updater). Пусто = отключено.
    #[serde(default)]
    pub update_endpoint: Option<String>,
    /// Проверять обновления лаунчера при старте.
    #[serde(default)]
    pub auto_check_updates: bool,
    /// Discord Rich Presence: ID приложения из Discord Developer Portal.
    #[serde(default)]
    pub discord_client_id: Option<String>,
    /// Свой Client ID приложения Azure AD для входа Microsoft. Пусто = встроенный.
    #[serde(default)]
    pub microsoft_client_id: Option<String>,
    /// Включить Discord Rich Presence.
    #[serde(default)]
    pub discord_rpc_enabled: bool,
    /// Пользователь сам менял галочку статуса (нужно для старых файлов настроек).
    #[serde(default)]
    pub discord_rpc_chosen: bool,
    pub last_instance: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "mono".to_string(),
            accent_color: None,
            custom_mode: "dark".to_string(),
            background: None,
            background_dim: 20,
            ui_transparency: 75,
            text_darken: 0,
            auto_update_mods: false,
            autostart: false,
            update_endpoint: None,
            auto_check_updates: true,
            discord_client_id: None,
            microsoft_client_id: None,
            discord_rpc_enabled: true,
            discord_rpc_chosen: false,
            curseforge_api_key: None,
            last_instance: None,
        }
    }
}

/// Одна сборка Minecraft.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    /// "vanilla" | "fabric" | "forge" | "neoforge" | "quilt"
    pub loader: String,
    pub loader_version: String,
    /// Выделенная память в мегабайтах (-Xmx).
    pub memory_mb: u32,
    /// Флаги Aikar для G1GC: ровнее тики и меньше лагов в больших сборках.
    pub aikar_flags: bool,
    /// Необязательный путь к системной Java (папка JDK или bin\java.exe).
    pub java_path: Option<String>,
    /// URL иконки сборки (аватар), необязательно — для модпаков из каталога.
    #[serde(default)]
    pub icon_url: Option<String>,
    pub mrpack_url: Option<String>,
    pub created_at: u64,
    #[serde(default)]
    pub last_played: u64,
    #[serde(default)]
    pub playtime_seconds: u64,
    /// Последний сервер, на который заходили: «host» или «host:port».
    #[serde(default)]
    pub last_server: Option<String>,
    /// Последний мир (имя папки в saves).
    #[serde(default)]
    pub last_world: Option<String>,
}

impl Default for Instance {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            mc_version: "1.21.1".to_string(),
            loader: "vanilla".to_string(),
            loader_version: String::new(),
            memory_mb: 4096,
            aikar_flags: false,
            java_path: None,
            icon_url: None,
            mrpack_url: None,
            created_at: 0,
            last_played: 0,
            playtime_seconds: 0,
            last_server: None,
            last_world: None,
        }
    }
}

impl Instance {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Название сборки не может быть пустым.".to_string());
        }
        if self.name.chars().count() > 60 {
            return Err("Название сборки слишком длинное (максимум 60 символов).".to_string());
        }
        if self.mc_version.trim().is_empty() {
            return Err("Укажите версию Minecraft.".to_string());
        }
        match self.loader.as_str() {
            "vanilla" => {}
            "fabric" | "quilt" | "forge" | "neoforge" => {
                if self.loader_version.trim().is_empty() {
                    return Err(format!("Для {} нужна версия загрузчика.", self.loader));
                }
            }
            other => return Err(format!("Неизвестный загрузчик: {other}")),
        }
        if !(512..=32768).contains(&self.memory_mb) {
            return Err("Память должна быть от 512 до 32768 МБ.".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub accounts: Vec<Account>,
    pub active_account: Option<String>,
    pub instances: Vec<Instance>,
    pub settings: Settings,
}

impl Store {
    pub fn load(path: &Path) -> Self {
        let mut store: Store = std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        // Старые файлы: статус был выключен по умолчанию. Теперь ID встроен,
        // поэтому включаем автоматически, пока пользователь сам не трогал галочку.
        if !store.settings.discord_rpc_chosen {
            store.settings.discord_rpc_enabled = true;
        }
        store
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Не удалось создать папку данных: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Не удалось сериализовать настройки: {e}"))?;
        std::fs::write(path, json).map_err(|e| format!("Не удалось сохранить настройки: {e}"))
    }
}

/// Папка сборки. Идентификаторы генерирует сам лаунчер,
/// поэтому обход путей из UI невозможен.
pub fn instance_dir(id: &str) -> PathBuf {
    lighty_launcher::core::AppState::data_dir()
        .join("instances")
        .join(id)
}

pub fn mods_dir(id: &str) -> PathBuf {
    instance_dir(id).join("mods")
}

pub fn resourcepacks_dir(id: &str) -> PathBuf {
    instance_dir(id).join("resourcepacks")
}

pub fn datapacks_dir(id: &str) -> PathBuf {
    instance_dir(id).join("datapacks")
}

pub fn modpacks_dir(id: &str) -> PathBuf {
    instance_dir(id).join("modpacks")
}

/// Короткий безопасный id: только ASCII, без разделителей путей.
pub fn new_instance_id(name: &str) -> String {
    let mut base: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    let base = base.trim_matches('-');
    let base = if base.is_empty() { "instance" } else { base };
    let base = &base[..base.len().min(24)];
    format!("{}-{:x}", base, now_secs() & 0xffff)
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
