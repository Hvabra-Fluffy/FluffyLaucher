// Fluffy — лаунчер Minecraft (Tauri 2 + lighty-launcher).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod curseforge;
mod discord;
mod game;
mod modrinth;
mod store;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use lighty_launcher::event::{
    ConsoleStream, Event, EventBus, JavaEvent, LaunchEvent, LoaderEvent,
};
use lighty_launcher::prelude::{Authenticator, MicrosoftAuth, OfflineAuth};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

use store::{Account, Instance, PcSpecs, Settings, Store};

/// Общее состояние приложения.
pub struct Fluffy {
    store: Mutex<Store>,
    store_path: PathBuf,
    /// id сборки → PID запущенного процесса.
    running: Arc<Mutex<HashMap<String, u32>>>,
    /// id сборки → время запуска (unix secs) для подсчёта времени в игре.
    launch_times: Arc<Mutex<HashMap<String, u64>>>,
    /// Один запуск за раз, чтобы прогресс и PID не путались.
    launch_lock: tokio::sync::Mutex<()>,
    /// Шина событий lighty-launcher.
    bus: Arc<EventBus>,
    /// HTTP-клиент с обязательным User-Agent для Modrinth.
    http: reqwest::Client,
    /// Ожидающее обновление лаунчера (tauri-plugin-updater).
    pending_update: std::sync::Mutex<Option<tauri_plugin_updater::Update>>,
    /// Discord Rich Presence клиент (если подключён).
    discord: std::sync::Arc<std::sync::Mutex<Option<discord::DiscordClient>>>,
    /// ID приложения Discord, для которого сейчас подключён клиент.
    discord_client_id: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// Текущий статус Discord — чтобы обновлять его по таймеру.
    discord_activity: std::sync::Arc<std::sync::Mutex<Option<DiscordActivity>>>,
}

/// Статус, который Fluffy показывает в Discord.
#[derive(Clone)]
struct DiscordActivity {
    details: String,
    state_text: String,
    start: Option<i64>,
    instance: Option<String>,
    server: Option<String>,
}

impl DiscordActivity {
    /// Статус в лаунчере (игра не запущена).
    fn launcher() -> Self {
        Self {
            details: "Играем в Fluffy Launcher".to_string(),
            state_text: "Fluffy".to_string(),
            start: None,
            instance: Some("Fluffy Launcher".to_string()),
            server: None,
        }
    }

    /// Отправляет статус в Discord. false = соединение потеряно.
    fn apply(&self, client: &discord::DiscordClient) -> bool {
        client
            .set_activity(
                &self.details,
                &self.state_text,
                self.start,
                self.instance.as_deref(),
                self.server.as_deref(),
            )
            .is_ok()
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Fluffy {
    fn instance(&self, id: &str) -> Result<Instance, String> {
        lock(&self.store)
            .instances
            .iter()
            .find(|instance| instance.id == id)
            .cloned()
            .ok_or_else(|| "Сборка не найдена.".to_string())
    }

    fn save_current(&self) -> Result<(), String> {
        lock(&self.store).save(&self.store_path)
    }
}

/// Путь к `latest.log` сборки. lighty пишет лог в game_dirs, а это общий кэш
/// `%APPDATA%\Fluffy\shared`, поэтому в папке сборки его может не быть.
/// Берём свежайший из двух мест — иначе «Логи» и разбор краша пустые.
fn game_log_path(instance_id: &str) -> std::path::PathBuf {
    let own = store::instance_dir(instance_id)
        .join("logs")
        .join("latest.log");
    let shared = game::shared_cache_dir().join("logs").join("latest.log");
    let modified = |path: &std::path::Path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
    };
    match (modified(&own), modified(&shared)) {
        (Some(a), Some(b)) if b > a => shared,
        (Some(_), _) => own,
        (None, Some(_)) => shared,
        (None, None) => own,
    }
}

// ---------------------------------------------------------------------------
// Аккаунты
// ---------------------------------------------------------------------------

/// Offline-вход: ник проверяется lighty, UUID детерминированный.
#[tauri::command]
async fn add_offline_account(
    state: State<'_, Fluffy>,
    username: String,
) -> Result<Account, String> {
    let username = username.trim().to_string();
    if username.is_empty() {
        return Err("Введите ник.".to_string());
    }

    let mut auth = OfflineAuth::new(username.as_str());
    let profile = auth
        .authenticate(Some(state.bus.as_ref()))
        .await
        .map_err(|e| format!("Ник не подходит: 3–16 символов, латиница, цифры и _. ({e})"))?;

    let account = Account {
        username: profile.username,
        uuid: profile.uuid,
        kind: "offline".to_string(),
    };

    {
        let mut store = lock(&state.store);
        if !store.accounts.iter().any(|a| a.uuid == account.uuid) {
            store.accounts.push(account.clone());
        }
        store.active_account = Some(account.uuid.clone());
    }
    state.save_current()?;
    Ok(account)
}

#[tauri::command]
fn set_active_account(state: State<'_, Fluffy>, uuid: String) -> Result<(), String> {
    {
        let mut store = lock(&state.store);
        if !store.accounts.iter().any(|a| a.uuid == uuid) {
            return Err("Аккаунт не найден.".to_string());
        }
        store.active_account = Some(uuid);
    }
    state.save_current()
}

#[tauri::command]
fn remove_account(state: State<'_, Fluffy>, uuid: String) -> Result<(), String> {
    {
        let mut store = lock(&state.store);
        store.accounts.retain(|account| account.uuid != uuid);
        if store.active_account.as_deref() == Some(uuid.as_str()) {
            store.active_account = store.accounts.first().map(|a| a.uuid.clone());
        }
    }
    state.save_current()
}

/// Открывает ссылку во внешнем браузере (нужно для Microsoft login и т.п.).
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Разрешены только http(s) ссылки.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/c", "start", "", &url])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Вход через Microsoft (Device Code Flow). Возвращает код для ввода на microsoft.com/link.
#[tauri::command]
async fn microsoft_login(
    app: tauri::AppHandle,
    state: State<'_, Fluffy>,
) -> Result<Account, String> {
    const DEFAULT_CLIENT_ID: &str = "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb";
    let client_id = {
        let store = lock(&state.store);
        store.settings.microsoft_client_id.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| DEFAULT_CLIENT_ID.to_string())
    };
    let mut auth = MicrosoftAuth::new(client_id);
    let app2 = app.clone();
    auth.set_device_code_callback(move |code, url| {
        let _ = app2.emit(
            "fluffy://ms-code",
            serde_json::json!({ "code": code, "url": url }),
        );
    });
    let profile = auth
        .authenticate(Some(state.bus.as_ref()))
        .await
        .map_err(|e| {
            let text = format!("{e}");
            let low = text.to_lowercase();
            if low.contains("403")
                || low.contains("forbidden")
                || low.contains("app registration")
                || low.contains("not permitted")
            {
                format!(
                    "Вход Microsoft не удался: {text}\nЭтот Client ID ещё не одобрен Mojang. Заявка: https://aka.ms/mce-reviewappid"
                )
            } else {
                format!("Вход Microsoft не удался: {text}")
            }
        })?;

    let account = Account {
        username: profile.username,
        uuid: profile.uuid,
        kind: "microsoft".to_string(),
    };
    {
        let mut store = lock(&state.store);
        if !store.accounts.iter().any(|a| a.uuid == account.uuid) {
            store.accounts.push(account.clone());
        }
        store.active_account = Some(account.uuid.clone());
    }
    state.save_current()?;
    Ok(account)
}

/// Пишет строку в %APPDATA%\Fluffy\discord.log — помогает понять,
/// почему статус не появился.
fn discord_log(state: &Fluffy, message: &str) {
    use std::io::Write;
    let path = state.store_path.with_file_name("discord.log");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "[{ts}] {message}");
    }
}

/// Подключает Discord Rich Presence, если он включён и ещё не подключён.
fn discord_ensure_connected(state: &Fluffy) -> Result<String, String> {
    let (enabled, user_id) = {
        let store = lock(&state.store);
        (
            store.settings.discord_rpc_enabled,
            store.settings.discord_client_id.clone(),
        )
    };
    if !enabled {
        if let Some(c) = lock(&state.discord).take() {
            c.close();
        }
        *lock(&state.discord_client_id) = None;
        discord_log(state, "отключено в настройках");
        return Ok("Discord Rich Presence отключён.".to_string());
    }
    let client_id = match discord::resolve_client_id(user_id.as_deref()) {
        Some(id) => id,
        None => {
            discord_log(state, "Client ID не задан");
            return Err("Client ID Discord не встроен в эту сборку. Укажите его в настройках.".to_string());
        }
    };
    // Переподключаем, если клиент не создан или client_id изменился.
    let need_reconnect = {
        let guard = lock(&state.discord);
        let id_guard = lock(&state.discord_client_id);
        guard.is_none() || id_guard.as_deref() != Some(client_id.as_str())
    };
    if need_reconnect {
        if let Some(c) = lock(&state.discord).take() {
            c.close();
        }
        let client = match discord::DiscordClient::connect(&client_id) {
            Ok(client) => client,
            Err(e) => {
                discord_log(state, &format!("connect {client_id}: {e}"));
                return Err(e);
            }
        };
        let act = lock(&state.discord_activity)
            .clone()
            .unwrap_or_else(DiscordActivity::launcher);
        *lock(&state.discord_activity) = Some(act.clone());
        if act.apply(&client) {
            discord_log(state, &format!("подключено, client_id={client_id}"));
        } else {
            discord_log(state, "status error после подключения");
        }
        *lock(&state.discord) = Some(client);
        *lock(&state.discord_client_id) = Some(client_id);
    }
    Ok("Discord Rich Presence подключён.".to_string())
}

/// Запоминает статус и отправляет его в Discord.
/// Если Discord закрылся, соединение сбрасывается и восстанавливается по таймеру.
fn discord_set_activity(state: &Fluffy, act: DiscordActivity) {
    *lock(&state.discord_activity) = Some(act.clone());
    let failed = match lock(&state.discord).as_ref() {
        Some(client) => !act.apply(client),
        None => false,
    };
    if failed {
        if let Some(c) = lock(&state.discord).take() {
            c.close();
        }
        *lock(&state.discord_client_id) = None;
        discord_log(state, "соединение потеряно, переподключаюсь");
    }
}

/// Подключает/отключает Discord Rich Presence по настройкам.
#[tauri::command]
fn discord_sync(state: State<'_, Fluffy>) -> Result<String, String> {
    discord_ensure_connected(state.inner())
}

/// Встроенный Client ID этой сборки (пусто = не встроен).
#[tauri::command]
fn discord_default_id() -> Option<String> {
    discord::builtin_client_id()
}

/// Отключает Discord Rich Presence.
#[tauri::command]
fn discord_disconnect(state: State<'_, Fluffy>) -> Result<(), String> {
    if let Some(c) = lock(&state.discord).take() {
        c.close();
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Сборки
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct CreateInstanceRequest {
    name: String,
    mc_version: String,
    loader: String,
    loader_version: String,
    memory_mb: u32,
    /// Необязательно: старый фронт без флагов Aikar тоже работает.
    #[serde(default)]
    aikar_flags: bool,
    java_path: Option<String>,
    #[serde(default)]
    icon_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpdateInstanceRequest {
    id: String,
    name: String,
    memory_mb: u32,
    #[serde(default)]
    aikar_flags: bool,
    java_path: Option<String>,
}

#[tauri::command]
async fn create_instance(
    state: State<'_, Fluffy>,
    req: CreateInstanceRequest,
) -> Result<Instance, String> {
    let mut instance = Instance {
        id: String::new(),
        name: req.name.trim().to_string(),
        mc_version: req.mc_version.trim().to_string(),
        loader: req.loader.trim().to_ascii_lowercase(),
        loader_version: req.loader_version.trim().to_string(),
        memory_mb: if req.memory_mb == 0 {
            4096
        } else {
            req.memory_mb.clamp(512, 32768)
        },
        aikar_flags: req.aikar_flags,
        java_path: req
            .java_path
            .map(|path| path.trim().to_string())
            .filter(|path| !path.is_empty()),
        icon_url: req.icon_url.clone().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        mrpack_url: None,
        created_at: store::now_secs(),
        last_played: 0,
        playtime_seconds: 0,
        last_server: None,
        last_world: None,
    };
    instance.validate()?;

    if let Some(java_path) = &instance.java_path {
        if game::java_home_from_path(std::path::Path::new(java_path)).is_none() {
            return Err("Java: укажите папку JDK или файл bin\\java.exe.".to_string());
        }
    }

    // Уникальный безопасный id (он же имя папки и ключ инстанса в lighty).
    let base = store::new_instance_id(&instance.name);
    let mut id = base.clone();
    let mut attempt = 1;
    while lock(&state.store)
        .instances
        .iter()
        .any(|existing| existing.id == id)
    {
        id = format!("{base}-{attempt}");
        attempt += 1;
        if attempt > 99 {
            return Err("Не удалось подобрать имя папки для сборки.".to_string());
        }
    }
    instance.id = id;

    let dir = store::instance_dir(&instance.id);
    tokio::fs::create_dir_all(dir.join("mods"))
        .await
        .map_err(|e| format!("Не удалось создать сборку: {e}"))?;
    tokio::fs::create_dir_all(dir.join("saves"))
        .await
        .map_err(|e| format!("Не удалось создать папку сохранений: {e}"))?;

    {
        let mut store = lock(&state.store);
        store.instances.push(instance.clone());
        store.settings.last_instance = Some(instance.id.clone());
    }
    state.save_current()?;
    Ok(instance)
}

#[tauri::command]
fn update_instance(state: State<'_, Fluffy>, req: UpdateInstanceRequest) -> Result<Instance, String> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err("Название сборки не может быть пустым.".to_string());
    }
    let java_path = req
        .java_path
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty());
    if let Some(path) = &java_path {
        if game::java_home_from_path(std::path::Path::new(path)).is_none() {
            return Err("Java: укажите папку JDK или файл bin\\java.exe.".to_string());
        }
    }

    let updated = {
        let mut store = lock(&state.store);
        let instance = store
            .instances
            .iter_mut()
            .find(|instance| instance.id == req.id)
            .ok_or_else(|| "Сборка не найдена.".to_string())?;
        instance.name = name;
        instance.memory_mb = req.memory_mb.clamp(512, 32768);
        instance.aikar_flags = req.aikar_flags;
        instance.java_path = java_path;
        instance.clone()
    };
    updated.validate()?;
    state.save_current()?;
    Ok(updated)
}

#[tauri::command]
async fn delete_instance(state: State<'_, Fluffy>, id: String) -> Result<(), String> {
    if lock(&state.running).contains_key(&id) {
        return Err("Сначала остановите игру.".to_string());
    }
    state.instance(&id)?;

    let dir = store::instance_dir(&id);
    match tokio::fs::remove_dir_all(&dir).await {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("Не удалось удалить папку сборки: {error}")),
    }

    {
        let mut store = lock(&state.store);
        store.instances.retain(|instance| instance.id != id);
        let next = store.instances.first().map(|i| i.id.clone());
        if store.settings.last_instance.as_deref() == Some(id.as_str()) {
            store.settings.last_instance = next;
        }
    }
    state.save_current()
}

#[tauri::command]
fn select_instance(state: State<'_, Fluffy>, id: String) -> Result<(), String> {
    {
        let mut store = lock(&state.store);
        if !store.instances.iter().any(|instance| instance.id == id) {
            return Err("Сборка не найдена.".to_string());
        }
        store.settings.last_instance = Some(id);
    }
    state.save_current()
}

#[tauri::command]
async fn launch_instance(
    app: tauri::AppHandle,
    state: State<'_, Fluffy>,
    id: String,
    // "server" или "world" — сразу зайти туда, где играли.
    target: Option<String>,
) -> Result<u32, String> {
    let instance = state.instance(&id)?;
    let account = {
        let store = lock(&state.store);
        store
            .active_account
            .as_ref()
            .and_then(|uuid| store.accounts.iter().find(|a| &a.uuid == uuid).cloned())
    };
    let account = account.ok_or_else(|| {
        "Сначала добавьте аккаунт: Настройки → Аккаунт.".to_string()
    })?;
    // Повтор при сетевом сбое видно в прогресс-баре сборки.
    let notify = |text: &str| {
        let _ = app.emit(
            "fluffy://progress",
            progress("install", text.to_string(), 0, 0),
        );
    };
    let join = match target.as_deref() {
        Some("server") => instance.last_server.clone().map(game::LaunchTarget::Server),
        Some("world") => instance.last_world.clone().map(game::LaunchTarget::World),
        _ => None,
    };
    let pid = game::launch(state.inner(), &instance, &account, &notify, join).await?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    lock(&state.launch_times).insert(id.clone(), now);
    {
        let mut store = lock(&state.store);
        if let Some(inst) = store.instances.iter_mut().find(|i| i.id == id) {
            inst.last_played = now;
        }
        let _ = store.save(&state.store_path);
    }

    // Discord Rich Presence: обновляем статус при запуске игры.
    let instance_name = instance.name.clone();
    let instance_id_for_log = instance.id.clone();
    let session_start = now as i64;
    let discord = state.discord.clone();
    let running_map = state.running.clone();
    let handle = app.clone();
    let discord_activity = state.discord_activity.clone();
    if !lock(&state.discord).is_some() {
        let _ = discord_ensure_connected(state.inner());
    }
    let game_activity = DiscordActivity {
        details: format!("Играем: {}", instance_name),
        state_text: "Fluffy Launcher".to_string(),
        start: Some(session_start),
        instance: Some(instance_name.clone()),
        server: None,
    };
    discord_set_activity(state.inner(), game_activity);
    // Фоновая задача: следим за latest.log и обновляем IP сервера.
    tauri::async_runtime::spawn(async move {
        let log_path = game_log_path(&instance_id_for_log);
        let mut last_server: Option<String> = None;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            // Проверяем, запущена ли ещё игра.
            let still_running = running_map.lock().unwrap_or_else(|p| p.into_inner()).contains_key(&instance_id_for_log);
            if !still_running {
                break;
            }
            if let Ok(raw) = tokio::fs::read_to_string(&log_path).await {
                // Ищем последнюю строку "Connecting to".
                let mut found: Option<String> = None;
                for line in raw.lines().rev() {
                    if let Some(idx) = line.find("Connecting to ") {
                        let rest = line[idx + "Connecting to ".len()..].trim();
                        // Формат: "host, port".
                        let parts: Vec<&str> = rest.split(',').collect();
                        let host = parts.get(0).map(|s| s.trim()).unwrap_or("");
                        let port = parts.get(1).map(|s| s.trim()).unwrap_or("25565");
                        if !host.is_empty() {
                            let server = if port == "25565" || port.is_empty() {
                                host.to_string()
                            } else {
                                format!("{}:{}", host, port)
                            };
                            found = Some(server);
                        }
                        break;
                    }
                }
                if let Some(server) = found {
                    if last_server.as_deref() != Some(&server) {
                        last_server = Some(server.clone());
                        let act = DiscordActivity {
                            details: format!("Играем: {}", instance_name),
                            state_text: "Fluffy Launcher".to_string(),
                            start: Some(session_start),
                            instance: Some(instance_name.clone()),
                            server: Some(server.clone()),
                        };
                        *discord_activity.lock().unwrap_or_else(|p| p.into_inner()) =
                            Some(act.clone());
                        if let Some(client) =
                            discord.lock().unwrap_or_else(|p| p.into_inner()).as_ref()
                        {
                            let _ = act.apply(client);
                        }
                    }
                }
            }
        }
        let _ = handle;
    });

    Ok(pid)
}

#[tauri::command]
async fn stop_instance(state: State<'_, Fluffy>, id: String) -> Result<(), String> {
    let instance = state.instance(&id)?;
    game::stop(state.inner(), &instance).await?;
    // Запоминаем последний сервер и мир — для кнопки «Продолжить».
    {
        let log_path = game_log_path(&id);
        if let Ok(raw) = std::fs::read_to_string(&log_path) {
            let mut server: Option<String> = None;
            let mut world: Option<String> = None;
            for line in raw.lines().rev() {
                if server.is_none() {
                    if let Some(idx) = line.find("Connecting to ") {
                        let rest = line[idx + "Connecting to ".len()..].trim();
                        let mut parts = rest.split(',');
                        let host = parts.next().unwrap_or("").trim();
                        let port = parts.next().unwrap_or("25565").trim();
                        if !host.is_empty() {
                            server = Some(if port.is_empty() || port == "25565" {
                                host.to_string()
                            } else {
                                format!("{host}:{port}")
                            });
                        }
                    }
                }
                if world.is_none() {
                    for marker in ["Preparing level \"", "Loading level \""] {
                        if let Some(idx) = line.find(marker) {
                            let rest = &line[idx + marker.len()..];
                            if let Some(end) = rest.find('"') {
                                let name = rest[..end].trim();
                                if !name.is_empty() {
                                    world = Some(name.to_string());
                                }
                            }
                        }
                    }
                }
                if server.is_some() && world.is_some() {
                    break;
                }
            }
            if server.is_some() || world.is_some() {
                let mut store = lock(&state.store);
                if let Some(inst) = store.instances.iter_mut().find(|inst| inst.id == id) {
                    if server.is_some() {
                        inst.last_server = server;
                    }
                    if world.is_some() {
                        inst.last_world = world;
                    }
                }
                let _ = store.save(&state.store_path);
            }
        }
    }
    let start = lock(&state.launch_times).remove(&id);
    // Discord Rich Presence: возвращаем статус лаунчера.
    discord_set_activity(state.inner(), DiscordActivity::launcher());
    if let Some(start) = start {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let delta = now.saturating_sub(start);
        let mut store = lock(&state.store);
        if let Some(inst) = store.instances.iter_mut().find(|i| i.id == id) {
            inst.playtime_seconds = inst.playtime_seconds.saturating_add(delta);
        }
        let _ = store.save(&state.store_path);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Modrinth
// ---------------------------------------------------------------------------

#[tauri::command]
async fn search_mods(
    state: State<'_, Fluffy>,
    mc_version: String,
    loader: String,
    query: String,
    offset: Option<u32>,
    limit: Option<u32>,
    sort: Option<String>,
    project_type: Option<String>,
) -> Result<Vec<modrinth::SearchHit>, String> {
    let offset = offset.unwrap_or(0).min(500);
    let limit = limit.unwrap_or(20).clamp(1, 50);
    let sort = sort.unwrap_or_else(|| "relevance".to_string());
    let project_type = project_type.unwrap_or_else(|| "mod".to_string());
    modrinth::search(&state.http, &mc_version, &loader, query.trim(), offset, limit, &sort, &project_type).await
}

#[tauri::command]
async fn list_mod_versions(
    state: State<'_, Fluffy>,
    instance_id: String,
    project_id: String,
    apply_loader: Option<bool>,
) -> Result<Vec<modrinth::VersionSummary>, String> {
    let instance = state.instance(&instance_id)?;
    modrinth::list_versions(&state.http, &instance, &project_id, apply_loader.unwrap_or(true)).await
}

#[tauri::command]
async fn install_mod(
    state: State<'_, Fluffy>,
    instance_id: String,
    project_id: String,
    version_id: Option<String>,
) -> Result<modrinth::InstalledMod, String> {
    let instance = state.instance(&instance_id)?;
    modrinth::install_mod(&state.http, &instance, &project_id, version_id.as_deref()).await
}

#[tauri::command]
async fn install_mods(
    state: State<'_, Fluffy>,
    instance_id: String,
    projects: Vec<String>,
) -> Result<Vec<modrinth::InstalledMod>, String> {
    let instance = state.instance(&instance_id)?;
    modrinth::install_many(&state.http, &instance, projects).await
}

#[tauri::command]
async fn uninstall_mod(
    state: State<'_, Fluffy>,
    instance_id: String,
    project_id: String,
) -> Result<(), String> {
    let instance = state.instance(&instance_id)?;
    modrinth::uninstall_mod(&instance, &project_id).await
}

#[tauri::command]
async fn list_installed_mods(
    state: State<'_, Fluffy>,
    instance_id: String,
) -> Result<Vec<modrinth::InstalledMod>, String> {
    let instance = state.instance(&instance_id)?;
    modrinth::list_installed(&instance).await
}

/// Удаляет любой jar из папки mods, включая поставленные модпаком.
#[tauri::command]
async fn remove_mod_file(
    state: State<'_, Fluffy>,
    instance_id: String,
    filename: String,
) -> Result<(), String> {
    let instance = state.instance(&instance_id)?;
    modrinth::remove_mod_file(&instance, &filename).await
}

/// Переносит .jar файлы в папку mods сборки (перетаскивание в окно).
#[tauri::command]
async fn import_mod_files(
    state: State<'_, Fluffy>,
    instance_id: String,
    paths: Vec<String>,
) -> Result<Vec<String>, String> {
    let instance = state.instance(&instance_id)?;
    if instance.loader == "vanilla" {
        return Err("В ванильную сборку моды не ставятся: выберите Fabric или другой загрузчик.".to_string());
    }
    let dir = store::mods_dir(&instance_id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Не удалось создать папку mods: {e}"))?;

    let mut imported = Vec::new();
    for raw in paths.iter().take(200) {
        let source = std::path::Path::new(raw);
        let Some(name) = source.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let name = name.trim().to_string();
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".jar") || lower.ends_with(".jar.disabled")) {
            continue;
        }
        if name.contains("..") {
            continue;
        }
        let Ok(meta) = tokio::fs::metadata(source).await else {
            continue;
        };
        if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
            continue;
        }
        let target = dir.join(&name);
        tokio::fs::copy(source, &target)
            .await
            .map_err(|e| format!("Не удалось скопировать {name}: {e}"))?;
        imported.push(name);
    }

    if imported.is_empty() {
        return Err("Нужны файлы .jar (до 64 МБ).".to_string());
    }
    Ok(imported)
}

/// Чинит сборку: повторно скачивает недостающие/повреждённые библиотеки и клиент.
#[tauri::command]
async fn repair_instance(
    app: tauri::AppHandle,
    state: State<'_, Fluffy>,
    id: String,
) -> Result<(), String> {
    let instance = state.instance(&id)?;
    let notify = |text: &str| {
        let _ = app.emit(
            "fluffy://progress",
            progress("install", text.to_string(), 0, 0),
        );
    };
    game::repair(state.inner(), &instance, &notify).await?;
    let _ = app.emit(
        "fluffy://progress",
        progress("install", "Файлы проверены".to_string(), 1, 1),
    );
    Ok(())
}

/// Возвращает характеристики ПК (ядра, ОЗУ, видеокарта) для автооптимизации.
#[tauri::command]
fn get_pc_specs() -> Result<PcSpecs, String> {
    use sysinfo::System;
    let mut sys = System::new_all();
    sys.refresh_all();
    let cpu_cores = sys.cpus().len() as u32;
    let total_ram_mb = sys.total_memory() / 1024 / 1024;
    let available_ram_mb = sys.available_memory() / 1024 / 1024;
    #[cfg(windows)]
    let gpu_name = {
        // Простой способ: через wmic, чтобы не тянуть windows crate.
        let out = std::process::Command::new("wmic")
            .args(["path", "win32_VideoController", "get", "name"])
            .output()
            .ok();
        out.and_then(|o| {
            let text = String::from_utf8_lossy(&o.stdout);
            text.lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty() && *l != "Name")
                .next()
                .map(|s| s.to_string())
        })
    };
    #[cfg(not(windows))]
    let gpu_name: Option<String> = None;
    Ok(PcSpecs {
        cpu_cores,
        total_ram_mb,
        available_ram_mb,
        gpu_name,
    })
}

/// Рекомендация по памяти (МБ) на основе ОЗУ.
fn recommend_memory_mb(total_ram_mb: u64) -> u32 {
    let rec: u64 = if total_ram_mb <= 4096 {
        2048
    } else if total_ram_mb <= 8192 {
        3072
    } else if total_ram_mb <= 12288 {
        4096
    } else if total_ram_mb <= 16384 {
        6144
    } else {
        8192
    };
    let cap = (total_ram_mb / 2).min(8192);
    rec.min(cap).max(1024) as u32
}

/// Подбирает настройки сборки под ПК: память и флаги Aikar.
#[tauri::command]
async fn optimize_instance(
    state: State<'_, Fluffy>,
    id: String,
) -> Result<String, String> {
    let instance = state.instance(&id)?;
    let specs = get_pc_specs()?;
    let memory = recommend_memory_mb(specs.total_ram_mb);
    let modded = matches!(instance.loader.as_str(), "fabric" | "forge" | "neoforge" | "quilt");
    let aikar = memory >= 4096 || modded;
    // Сохраняем.
    {
        let mut store = lock(&state.store);
        if let Some(inst) = store.instances.iter_mut().find(|i| i.id == id) {
            inst.memory_mb = memory;
            inst.aikar_flags = aikar;
        } else {
            return Err("Сборка не найдена.".to_string());
        }
        store.save(&state.store_path).map_err(|e| e.to_string())?;
    }
    Ok(format!(
        "Подобрано: память {} МБ, Aikar {} (ядра: {}, ОЗУ: {} МБ, GPU: {}).",
        memory,
        if aikar { "вкл" } else { "выкл" },
        specs.cpu_cores,
        specs.total_ram_mb,
        specs.gpu_name.as_deref().unwrap_or("не определена")
    ))
}

/// Ключ CurseForge из настроек. Пустой = каталог CurseForge недоступен.
fn curseforge_key(state: &Fluffy) -> Result<String, String> {
    lock(&state.store)
        .settings
        .curseforge_api_key
        .clone()
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| {
            "Не задан API ключ CurseForge. Вставьте свой ключ в Настройки → Моды → API ключ CurseForge.".to_string()
        })
}

/// Ищет моды в каталоге CurseForge.
#[tauri::command]
async fn search_curseforge_mods(
    state: State<'_, Fluffy>,
    mc_version: String,
    loader: String,
    query: String,
    offset: Option<u32>,
    limit: Option<u32>,
    content_type: Option<String>,
) -> Result<Vec<modrinth::SearchHit>, String> {
    let api_key = curseforge_key(state.inner())?;
    let offset = offset.unwrap_or(0).min(500);
    let limit = limit.unwrap_or(20).clamp(1, 50);
    let content_type = content_type.unwrap_or_else(|| "mod".to_string());
    let class_id = match content_type.as_str() {
        "mod" => 6u32,
        "modpack" => 4471u32,
        "resourcepack" => 12u32,
        "datapack" => 6945u32,
        _ => 6u32,
    };
    curseforge::search(&state.http, &mc_version, &loader, query.trim(), offset, limit, &api_key, class_id).await
}

/// Ставит мод из CurseForge (последняя совместимая версия).
#[tauri::command]
async fn install_curseforge_mod(
    state: State<'_, Fluffy>,
    instance_id: String,
    mod_id: u32,
) -> Result<modrinth::InstalledMod, String> {
    let instance = state.instance(&instance_id)?;
    let api_key = curseforge_key(state.inner())?;
    curseforge::install_mod(&state.http, &instance, mod_id, &api_key).await
}

/// Универсальная установка контента Modrinth по типу.
#[tauri::command]
async fn install_modrinth_content(
    state: State<'_, Fluffy>,
    instance_id: String,
    project_id: String,
    content_type: String,
    version_id: Option<String>,
) -> Result<(), String> {
    let instance = state.instance(&instance_id)?;
    let version_id = version_id.as_deref();
    match content_type.as_str() {
        "mod" => {
            modrinth::install_mod(&state.http, &instance, &project_id, version_id).await?;
        }
        "resourcepack" => {
            modrinth::install_resourcepack(&state.http, &instance, &project_id, version_id).await?;
        }
        "datapack" => {
            modrinth::install_datapack(&state.http, &instance, &project_id, version_id).await?;
        }
        "modpack" => {
            let url = modrinth::get_modpack_url(&state.http, &instance, &project_id, version_id).await?;
            game::install_modpack(state.inner(), &instance, &url).await?;
            {
                let mut store = lock(&state.store);
                if let Some(item) = store.instances.iter_mut().find(|i| i.id == instance_id) {
                    item.mrpack_url = Some(url);
                }
            }
            state.save_current()?;
        }
        _ => return Err("Неизвестный тип контента.".to_string()),
    }
    Ok(())
}

/// Список версий контента CurseForge, совместимых со сборкой.
#[tauri::command]
async fn list_curseforge_versions(
    state: State<'_, Fluffy>,
    instance_id: String,
    mod_id: u32,
    content_type: Option<String>,
) -> Result<Vec<modrinth::VersionSummary>, String> {
    let instance = state.instance(&instance_id)?;
    let api_key = curseforge_key(state.inner())?;
    let content_type = content_type.unwrap_or_else(|| "mod".to_string());
    curseforge::list_versions(&state.http, &instance, mod_id, &api_key, &content_type).await
}

/// Универсальная установка контента CurseForge по типу.
#[tauri::command]
async fn install_curseforge_content(
    state: State<'_, Fluffy>,
    instance_id: String,
    mod_id: u32,
    content_type: String,
    version_id: Option<String>,
) -> Result<(), String> {
    let instance = state.instance(&instance_id)?;
    let version_id = version_id.as_deref().and_then(|v| v.parse::<u32>().ok());
    let api_key = curseforge_key(state.inner())?;
    curseforge::install_content(&state.http, &instance, mod_id, &api_key, &content_type, version_id).await
}

/// Включает или отключает мод в сборке (переименование `.jar` ⇄ `.jar.disabled`).
#[tauri::command]
async fn set_mod_enabled(
    state: State<'_, Fluffy>,
    instance_id: String,
    filename: String,
    enabled: bool,
) -> Result<(), String> {
    let instance = state.instance(&instance_id)?;
    modrinth::set_mod_enabled(&instance, &filename, enabled).await
}

/// Проверяет обновления и (если включено) молча ставит их.
#[tauri::command]
async fn check_mod_updates(
    state: State<'_, Fluffy>,
    instance_id: String,
) -> Result<Vec<modrinth::ModUpdate>, String> {
    let instance = state.instance(&instance_id)?;
    let (auto_update, api_key) = {
        let store = lock(&state.store);
        (
            store.settings.auto_update_mods,
            store.settings.curseforge_api_key.clone().unwrap_or_default(),
        )
    };
    modrinth::check_updates(&state.http, &instance, auto_update, &api_key).await
}

/// Один совет по крашу простыми словами.
#[derive(Serialize)]
struct CrashHint {
    title: String,
    detail: String,
}

/// Разбирает последний краш и лог игры: что случилось и что делать.
#[tauri::command]
async fn explain_crash(
    state: State<'_, Fluffy>,
    instance_id: String,
) -> Result<Vec<CrashHint>, String> {
    state.instance(&instance_id)?;
    let base = store::instance_dir(&instance_id);
    let mut text = String::new();

    // Свежий краш-репорт важнее лога.
    if let Ok(mut entries) = tokio::fs::read_dir(base.join("crash-reports")).await {
        let mut newest: Option<(u64, std::path::PathBuf)> = None;
        while let Ok(Some(entry)) = entries.next_entry().await {
            let Ok(meta) = entry.metadata().await else {
                continue;
            };
            let time = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if newest.as_ref().map(|(best, _)| time > *best).unwrap_or(true) {
                newest = Some((time, entry.path()));
            }
        }
        if let Some((_, path)) = newest {
            if let Ok(raw) = tokio::fs::read_to_string(&path).await {
                text.push_str(&raw);
                text.push('\n');
            }
        }
    }
    if let Ok(raw) = tokio::fs::read_to_string(game_log_path(&instance_id)).await {
        let tail: Vec<&str> = raw.lines().rev().take(600).collect();
        for line in tail.iter().rev() {
            text.push_str(line);
            text.push('\n');
        }
    }

    if text.is_empty() {
        return Ok(vec![CrashHint {
            title: "Логов нет".to_string(),
            detail: "Сборка ещё не запускалась или папка logs пуста. Запустите игру и повторите."
                .to_string(),
        }]);
    }

    let lower = text.to_lowercase();
    let mut found: Vec<(&str, &str)> = Vec::new();
    if lower.contains("outofmemoryerror")
        || lower.contains("java heap space")
        || lower.contains("paging file")
    {
        found.push((
            "Не хватает памяти",
            "Игре мало -Xmx. Откройте настройки сборки и добавьте 1–2 ГБ памяти. Также закройте браузер и другие тяжёлые программы.",
        ));
    }
    if lower.contains("unsupportedclassversionerror") {
        found.push((
            "Java слишком старая",
            "Мод или игра собраны под новую Java. Запустите «Починить сборку» или в настройках Java укажите JDK нужной версии.",
        ));
    }
    if lower.contains("incompatible mod set")
        || lower.contains("incompatible mods found")
        || lower.contains("requires any version")
    {
        found.push((
            "Моды несовместимы друг с другом",
            "Часть модов требует другую версию. Отключите недавно добавленные моды и запускайте по одному.",
        ));
    }
    if lower.contains("mixin apply failed") || lower.contains("mixin transformation") {
        found.push((
            "Мод не под эту версию",
            "Mixin упал: один из модов собран для другой версии Minecraft или загрузчика. Уберите последние установленные моды.",
        ));
    }
    if lower.contains("missing or unsupported mandatory dependencies")
        || lower.contains("which is missing")
    {
        found.push((
            "Не хватает мода-зависимости",
            "У мода нет нужной библиотеки (например Fabric API). Откройте каталог и установите то, что он просит.",
        ));
    }
    if lower.contains("classnotfoundexception") || lower.contains("noclassdeffounderror") {
        found.push((
            "Не хватает файла или библиотеки",
            "Нажмите «Починить сборку»: Fluffy докачает недостающие файлы.",
        ));
    }
    if lower.contains("exception_access_violation")
        || lower.contains("0xc0000005")
        || lower.contains("exit code: -1073741819")
    {
        found.push((
            "Сбой драйвера видеокарты",
            "Обновите драйвер видеокарты и отключите моды с шейдерами. Иногда помогает запуск без OptiFine/Iris.",
        ));
    }
    if lower.contains("pixel format not accelerated") || lower.contains("opengl 3") {
        found.push((
            "Видеокарта не поддерживает OpenGL",
            "Поставьте свежий драйвер видеокарты. На старых ноутбуках Minecraft 1.17+ может не запуститься.",
        ));
    }
    if lower.contains("failed to download")
        || lower.contains("sockettimeout")
        || lower.contains("connection refused")
        || lower.contains("unable to access")
    {
        found.push((
            "Проблема с сетью",
            "Fluffy не смог скачать файлы. Проверьте интернет или VPN и нажмите «Починить сборку».",
        ));
    }
    // Дисконект с сервера: у offline-ника нет токена Mojang, поэтому
    // сервера с online-mode=true выкидывают сразу после входа.
    if lower.contains("failed to verify username")
        || lower.contains("multiplayer.disconnect.invalid_session")
        || lower.contains("invalid session")
        || lower.contains("failed to login")
        || lower.contains("authentication servers")
    {
        found.push((
            "Сервер не принял аккаунт",
            "Сервер проверяет аккаунт через Mojang, а Fluffy сейчас входит по нику (offline), без лицензии. Поэтому сервер сразу выкидывает. Заходить можно только на сервера с online-mode=false. Если сервер ваш — в server.properties поставьте online-mode=false и перезапустите сервер.",
        ));
    }
    if lower.contains("unknown host")
        || lower.contains("address family not supported")
        || lower.contains("no route to host")
        || lower.contains("connect timed out")
    {
        found.push((
            "Сервер не найден",
            "Проверьте адрес и порт: например play.myserver.ru или play.myserver.ru:25566. Если в адресе стоит порт, он должен совпадать с портом сервера.",
        ));
    }
    if lower.contains("outdated client")
        || lower.contains("outdated server")
        || lower.contains("incompatible client")
    {
        found.push((
            "Версия не совпадает с сервером",
            "Сервер и игра должны быть одной версии. Проверьте версию сборки и версию сервера.",
        ));
    }
    if lower.contains("mismatched mod channel list")
        || lower.contains("mods rejected")
        || lower.contains("mod rejections")
    {
        found.push((
            "Моды не совпадают с сервером",
            "На сервере другой набор модов. Поставьте те же моды и версии, что на сервере.",
        ));
    }

    let hints: Vec<CrashHint> = found
        .into_iter()
        .map(|(title, detail)| CrashHint {
            title: title.to_string(),
            detail: detail.to_string(),
        })
        .collect();

    if hints.is_empty() {
        let mut reason = String::new();
        for line in text.lines() {
            if let Some(rest) = line.trim().strip_prefix("The game crashed whilst ") {
                reason = rest.trim_end_matches('.').to_string();
                break;
            }
        }
        let detail = if reason.is_empty() {
            "Однозначной причины не нашёл. Откройте вкладку «Логи» и посмотрите последние строки с ERROR."
                .to_string()
        } else {
            format!("Minecraft пишет: «{reason}». Полный текст — во вкладке «Логи» и в папке crash-reports.")
        };
        return Ok(vec![CrashHint {
            title: "Причина не распознана".to_string(),
            detail,
        }]);
    }
    Ok(hints)
}

/// Скачивает Temurin под версию Java этой сборки.
#[tauri::command]
async fn install_java(
    app: tauri::AppHandle,
    state: State<'_, Fluffy>,
    instance_id: String,
) -> Result<String, String> {
    let instance = state.instance(&instance_id)?;
    let dir = store::instance_dir(&instance_id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Не удалось создать папку сборки: {e}"))?;
    let notify = |text: &str| {
        let _ = app.emit(
            "fluffy://progress",
            progress("install", text.to_string(), 0, 0),
        );
    };
    game::install_java(state.inner(), &instance, &notify).await
}

#[tauri::command]
async fn install_modpack(
    state: State<'_, Fluffy>,
    instance_id: String,
    url: String,
) -> Result<(), String> {
    let instance = state.instance(&instance_id)?;
    game::install_modpack(state.inner(), &instance, &url).await?;
    {
        let mut store = lock(&state.store);
        if let Some(item) = store.instances.iter_mut().find(|i| i.id == instance_id) {
            item.mrpack_url = Some(url);
        }
    }
    state.save_current()
}

// ---------------------------------------------------------------------------
// Скриншоты, логи и папки сборки
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct ScreenshotInfo {
    filename: String,
    path: String,
    size: u64,
    modified: u64,
}

/// Скриншоты сборки: только картинки, новые сверху.
#[tauri::command]
async fn list_screenshots(
    state: State<'_, Fluffy>,
    instance_id: String,
) -> Result<Vec<ScreenshotInfo>, String> {
    state.instance(&instance_id)?;
    let dir = store::instance_dir(&instance_id).join("screenshots");
    let mut shots = Vec::new();
    let mut entries = match tokio::fs::read_dir(&dir).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(shots),
        Err(error) => return Err(format!("Не удалось прочитать скриншоты: {error}")),
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if ![".png", ".jpg", ".jpeg", ".webp"]
            .iter()
            .any(|ext| lower.ends_with(ext))
        {
            continue;
        }
        let Ok(meta) = entry.metadata().await else {
            continue;
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        shots.push(ScreenshotInfo {
            filename: name,
            path: dir.join(entry.file_name()).to_string_lossy().to_string(),
            size: meta.len(),
            modified,
        });
    }
    shots.sort_by(|a, b| b.modified.cmp(&a.modified));
    Ok(shots)
}

/// Удаляет один скриншот сборки.
#[tauri::command]
async fn delete_screenshot(
    state: State<'_, Fluffy>,
    instance_id: String,
    filename: String,
) -> Result<(), String> {
    state.instance(&instance_id)?;
    let name = filename.trim();
    if name.is_empty()
        || name.len() > 180
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
    {
        return Err("Некорректное имя скриншота.".to_string());
    }
    let path = store::instance_dir(&instance_id)
        .join("screenshots")
        .join(name);
    tokio::fs::remove_file(&path)
        .await
        .map_err(|e| format!("Не удалось удалить скриншот: {e}"))
}

/// Последние строки `logs/latest.log` этой сборки.
#[tauri::command]
async fn read_game_log(
    state: State<'_, Fluffy>,
    instance_id: String,
) -> Result<Vec<String>, String> {
    state.instance(&instance_id)?;
    let path = game_log_path(&instance_id);
    let raw = match tokio::fs::read_to_string(&path).await {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Не удалось прочитать лог: {error}")),
    };
    let lines: Vec<String> = raw.lines().map(|line| line.to_string()).collect();
    let start = lines.len().saturating_sub(600);
    Ok(lines[start..].to_vec())
}

/// Делает бэкап папки saves сборки в backups/<timestamp>.
#[tauri::command]
async fn backup_worlds(
    state: State<'_, Fluffy>,
    instance_id: String,
) -> Result<String, String> {
    state.instance(&instance_id)?;
    let base = store::instance_dir(&instance_id);
    let saves = base.join("saves");
    if !saves.exists() {
        return Err("Папка saves не найдена.".to_string());
    }
    let backup_root = base.join("backups");
    tokio::fs::create_dir_all(&backup_root)
        .await
        .map_err(|e| format!("Не удалось создать backups: {e}"))?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dest = backup_root.join(format!("saves-{ts}"));
    copy_dir_recursive(&saves, &dest).await?;
    Ok(dest.to_string_lossy().to_string())
}

async fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    tokio::fs::create_dir_all(dst)
        .await
        .map_err(|e| format!("create_dir: {e}"))?;
    let mut entries = tokio::fs::read_dir(src)
        .await
        .map_err(|e| format!("read_dir: {e}"))?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let ft = entry.file_type().await.map_err(|e| format!("file_type: {e}"))?;
        if ft.is_dir() {
            Box::pin(copy_dir_recursive(&from, &to)).await?;
        } else {
            tokio::fs::copy(&from, &to)
                .await
                .map_err(|e| format!("copy: {e}"))?;
        }
    }
    Ok(())
}

/// Возвращает последнюю release-версию Minecraft с Mojang API.
#[tauri::command]
async fn latest_mc_version(state: State<'_, Fluffy>) -> Result<String, String> {
    let resp = state
        .http
        .get("https://launchermeta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await
        .map_err(|e| format!("Сеть: {e}"))?;
    let json: serde_json::Value = resp.json().await.map_err(|e| format!("JSON: {e}"))?;
    let latest = json
        .get("latest")
        .and_then(|v| v.get("release"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if latest.is_empty() {
        return Err("Не удалось получить версию.".to_string());
    }
    Ok(latest)
}

/// Включает/выключает автозапуск лаунчера при старте Windows.
#[tauri::command]
fn set_autostart(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = exe.to_string_lossy().to_string();
    if enabled {
        let status = std::process::Command::new("reg")
            .args([
                "add",
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                "/v",
                "Fluffy",
                "/t",
                "REG_SZ",
                "/d",
                &exe_str,
                "/f",
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Не удалось добавить автозапуск.".to_string());
        }
    } else {
        let _ = std::process::Command::new("reg")
            .args([
                "delete",
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                "/v",
                "Fluffy",
                "/f",
            ])
            .status();
    }
    Ok(())
}

/// Копирует fluffy.json в папку Загрузки.
#[tauri::command]
fn export_settings(state: State<'_, Fluffy>) -> Result<String, String> {
    let home = std::env::var("USERPROFILE").map_err(|_| "USERPROFILE не найден.".to_string())?;
    let downloads = std::path::PathBuf::from(home).join("Downloads");
    std::fs::create_dir_all(&downloads).ok();
    let dest = downloads.join("fluffy-settings.json");
    std::fs::copy(&state.store_path, &dest)
        .map_err(|e| format!("Не удалось экспортировать: {e}"))?;
    Ok(dest.to_string_lossy().to_string())
}

/// Информация об обновлении лаунчера.
#[derive(serde::Serialize, Clone)]
struct UpdateInfo {
    version: String,
    current_version: String,
    body: Option<String>,
    date: Option<String>,
}

/// Проверяет наличие обновления лаунчера.
#[tauri::command]
async fn check_update(
    app: tauri::AppHandle,
    state: State<'_, Fluffy>,
    endpoint: Option<String>,
) -> Result<Option<UpdateInfo>, String> {
    let mut builder = app.updater_builder();
    if let Some(url) = endpoint.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let parsed = url::Url::parse(&url).map_err(|e| format!("Некорректный URL: {e}"))?;
        builder = builder.endpoints(vec![parsed]).map_err(|e| e.to_string())?;
    }
    let updater = builder.build().map_err(|e| e.to_string())?;
    match updater.check().await {
        Ok(Some(update)) => {
            let info = UpdateInfo {
                version: update.version.clone(),
                current_version: update.current_version.clone(),
                body: update.body.clone(),
                date: update.date.map(|d| d.to_string()),
            };
            *lock(&state.pending_update) = Some(update);
            Ok(Some(info))
        }
        Ok(None) => {
            *lock(&state.pending_update) = None;
            Ok(None)
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Скачивает и устанавливает ожидающее обновление лаунчера.
#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    state: State<'_, Fluffy>,
) -> Result<(), String> {
    let update = lock(&state.pending_update)
        .take()
        .ok_or_else(|| "Нет ожидающего обновления.".to_string())?;
    let handle = app.clone();
    update
        .download_and_install(
            |chunk, _total| {
                let _ = handle.emit(
                    "fluffy://update-progress",
                    serde_json::json!({ "chunk": chunk }),
                );
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Открывает папку сборки в Проводнике: game, mods, screenshots, logs, crash.
#[tauri::command]
fn open_instance_folder(
    state: State<'_, Fluffy>,
    instance_id: String,
    folder: String,
) -> Result<(), String> {
    state.instance(&instance_id)?;
    let base = store::instance_dir(&instance_id);
    let path = match folder.as_str() {
        "mods" => base.join("mods"),
        "screenshots" => base.join("screenshots"),
        "logs" => base.join("logs"),
        "crash" => base.join("crash-reports"),
        _ => base.clone(),
    };
    std::fs::create_dir_all(&path)
        .map_err(|e| format!("Не удалось создать папку: {e}"))?;
    let mut command = std::process::Command::new("explorer");
    command.arg(&path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Не удалось открыть папку: {e}"))
}

// ---------------------------------------------------------------------------
// Java и настройки
// ---------------------------------------------------------------------------

#[tauri::command]
async fn detect_java() -> Result<Vec<game::JavaInfo>, String> {
    Ok(game::detect_java().await)
}

#[tauri::command]
fn set_instance_java(
    state: State<'_, Fluffy>,
    id: String,
    java_path: Option<String>,
) -> Result<(), String> {
    let cleaned = java_path
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty());

    if let Some(path) = &cleaned {
        if game::java_home_from_path(std::path::Path::new(path)).is_none() {
            return Err("Java: укажите папку JDK или файл bin\\java.exe.".to_string());
        }
    }

    {
        let mut store = lock(&state.store);
        let instance = store
            .instances
            .iter_mut()
            .find(|instance| instance.id == id)
            .ok_or_else(|| "Сборка не найдена.".to_string())?;
        instance.java_path = cleaned;
    }
    state.save_current()
}

#[tauri::command]
fn save_settings(state: State<'_, Fluffy>, settings: Settings) -> Result<Settings, String> {
    let mut settings = settings;
    // Старые названия тем переводим в новые.
    settings.theme = match settings.theme.as_str() {
        "dark" => "mono".to_string(),
        "light" => "light".to_string(),
        other => other.to_string(),
    };
    if settings.custom_mode != "light" {
        settings.custom_mode = "dark".to_string();
    }
    settings.background = settings
        .background
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    if let Some(background) = &settings.background {
        let allowed = background.starts_with("https://")
            || background.starts_with("http://")
            || background.starts_with("data:image/");
        if !allowed {
            return Err("Фон: нужна ссылка http(s) или data:image/…".to_string());
        }
        if background.len() > 16_000_000 {
            return Err("Фон слишком большой (максимум ~12 МБ).".to_string());
        }
    }
    settings.background_dim = settings.background_dim.min(60);
    settings.ui_transparency = settings.ui_transparency.min(100);
    settings.text_darken = settings.text_darken.min(100);
    settings.discord_client_id = settings
        .discord_client_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    settings.curseforge_api_key = settings
        .curseforge_api_key
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    {
        let mut store = lock(&state.store);
        store.settings = settings.clone();
    }
    state.save_current()?;
    Ok(settings)
}

#[tauri::command]
fn set_theme(state: State<'_, Fluffy>, theme: String) -> Result<String, String> {
    let theme = match theme.as_str() {
        "dark" => "mono",
        "light" => "light",
        other => other,
    };
    {
        let mut store = lock(&state.store);
        store.settings.theme = theme.to_string();
    }
    state.save_current()?;
    Ok(theme.to_string())
}

/// Одна запись версии Minecraft из манифеста Mojang.
#[derive(serde::Serialize, Clone)]
struct McVersion {
    id: String,
    kind: String,
}

/// Список всех версий Minecraft с серверов Mojang (релизы, снапшоты,
/// старые альфа/бета). Возвращается с типом, чтобы фронтенд мог
/// отфильтровывать снапшоты кнопкой.
#[tauri::command]
async fn list_minecraft_versions(state: State<'_, Fluffy>) -> Result<Vec<McVersion>, String> {
    #[derive(serde::Deserialize)]
    struct Entry {
        id: String,
        #[serde(rename = "type")]
        kind: String,
    }
    #[derive(serde::Deserialize)]
    struct Manifest {
        versions: Vec<Entry>,
    }

    let response = state
        .http
        .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await
        .map_err(|e| format!("Не удалось получить список версий Minecraft: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("Mojang вернул {}", response.status()));
    }
    let manifest: Manifest = response
        .json()
        .await
        .map_err(|e| format!("Некорректный ответ Mojang: {e}"))?;
    Ok(manifest
        .versions
        .into_iter()
        .map(|entry| McVersion { id: entry.id, kind: entry.kind })
        .collect())
}

/// Версии загрузчика для выбранной версии Minecraft, новые сверху.
/// Пустой список = не удалось узнать, пользователь вводит версию сам.
#[tauri::command]
async fn list_loader_versions(
    state: State<'_, Fluffy>,
    mc_version: String,
    loader: String,
) -> Result<Vec<String>, String> {
    let mc = mc_version.trim().to_string();
    let loader = loader.trim().to_ascii_lowercase();
    if mc.is_empty() {
        return Ok(Vec::new());
    }
    let client = &state.http;

    match loader.as_str() {
        "fabric" => {
            #[derive(serde::Deserialize)]
            struct Loader {
                version: String,
                #[serde(default)]
                stable: bool,
            }
            #[derive(serde::Deserialize)]
            struct Entry {
                loader: Loader,
            }
            let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc}");
            let list: Vec<Entry> = match fetch_json(client, &url).await {
                Ok(list) => list,
                Err(_) => return Ok(Vec::new()),
            };
            let mut out: Vec<String> = Vec::new();
            // Стабильные сборки — первыми: их и подставляем по умолчанию.
            for stable in [true, false] {
                for entry in &list {
                    if entry.loader.stable == stable && !out.contains(&entry.loader.version) {
                        out.push(entry.loader.version.clone());
                    }
                }
            }
            Ok(out)
        }
        "quilt" => {
            #[derive(serde::Deserialize)]
            struct Loader {
                version: String,
            }
            #[derive(serde::Deserialize)]
            struct Entry {
                #[serde(default)]
                version: Option<String>,
                #[serde(default)]
                loader: Option<Loader>,
            }
            let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc}");
            let list: Vec<Entry> = match fetch_json(client, &url).await {
                Ok(list) => list,
                Err(_) => return Ok(Vec::new()),
            };
            let mut out: Vec<String> = list
                .into_iter()
                .filter_map(|entry| entry.loader.map(|l| l.version).or(entry.version))
                .collect();
            out.dedup();
            out.sort_by(|a, b| version_key(b).cmp(&version_key(a)));
            Ok(out)
        }
        "forge" => {
            let url = "https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json";
            let map: std::collections::HashMap<String, Vec<String>> =
                match fetch_json(client, url).await {
                    Ok(map) => map,
                    Err(_) => return Ok(Vec::new()),
                };
            // Forge в манифесте пишет «1.20.6-50.2.15», а сборке нужна
            // только версия загрузчика: отрезаем префикс версии Minecraft.
            let prefix = format!("{mc}-");
            let mut out: Vec<String> = map
                .get(&mc)
                .map(|list| {
                    list.iter()
                        .map(|version| {
                            version
                                .strip_prefix(&prefix)
                                .unwrap_or(version)
                                .to_string()
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.sort_by(|a, b| version_key(b).cmp(&version_key(a)));
            out.dedup();
            Ok(out)
        }
        "neoforge" => {
            // NeoForge с 1.20.2 выпускается как <minor>.<patch>.<build>,
            // например 1.21.1 → 21.1.x. Более старые версии оставляем вручную.
            let parts: Vec<&str> = mc.split('.').collect();
            let minor: u32 = parts.get(1).and_then(|p| p.parse().ok()).unwrap_or(0);
            let patch: u32 = parts.get(2).and_then(|p| p.parse().ok()).unwrap_or(0);
            if parts.first() != Some(&"1") || minor < 20 || (minor == 20 && patch < 2) {
                return Ok(Vec::new());
            }
            let prefix = if parts.get(2).is_some() {
                format!("{minor}.{patch}.")
            } else {
                format!("{minor}.")
            };
            #[derive(serde::Deserialize)]
            struct Listing {
                #[serde(default)]
                versions: Vec<String>,
            }
            let url = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
            let listing: Listing = match fetch_json(client, url).await {
                Ok(listing) => listing,
                Err(_) => return Ok(Vec::new()),
            };
            let mut out: Vec<String> = listing
                .versions
                .into_iter()
                .filter(|version| version.starts_with(&prefix))
                .collect();
            out.sort_by(|a, b| version_key(b).cmp(&version_key(a)));
            out.dedup();
            Ok(out)
        }
        _ => Ok(Vec::new()),
    }
}

/// GET + JSON: одинаковый разбор для всех списков версий загрузчиков.
async fn fetch_json<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    url: &str,
) -> Result<T, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Запрос не удался: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("Сервер вернул {}", response.status()));
    }
    response
        .json::<T>()
        .await
        .map_err(|e| format!("Некорректный ответ: {e}"))
}

/// Числовой ключ версии: "0.16.10" больше, чем "0.16.9".
fn version_key(version: &str) -> Vec<u32> {
    version
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

#[tauri::command]
fn get_bootstrap(state: State<'_, Fluffy>) -> Result<serde_json::Value, String> {
    let store = lock(&state.store);
    let running = lock(&state.running).clone();
    Ok(serde_json::json!({
        "accounts": &store.accounts,
        "active_account": &store.active_account,
        "instances": &store.instances,
        "settings": &store.settings,
        "running": running,
        "version": env!("CARGO_PKG_VERSION"),
        "data_dir": lighty_launcher::core::AppState::data_dir().to_string_lossy(),
        "user_agent": modrinth::USER_AGENT,
    }))
}

// ---------------------------------------------------------------------------
// События lighty → UI
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
struct ProgressPayload {
    stage: String,
    text: String,
    current: u64,
    total: u64,
    percent: f64,
}

fn progress(stage: &str, text: String, current: u64, total: u64) -> ProgressPayload {
    let percent = if total > 0 {
        (current as f64 * 100.0 / total as f64).clamp(0.0, 100.0)
    } else {
        0.0
    };
    ProgressPayload {
        stage: stage.to_string(),
        text,
        current,
        total,
        percent,
    }
}

/// Переливает события lighty в окно: живой прогресс и консоль игры.
fn spawn_event_forwarder(
    handle: tauri::AppHandle,
    bus: Arc<EventBus>,
    running: Arc<Mutex<HashMap<String, u32>>>,
) {
    let mut receiver = bus.subscribe();
    tauri::async_runtime::spawn(async move {
        let mut total: u64 = 0;
        let mut downloaded: u64 = 0;
        // Прогресс приходит на каждый кусок файла — это десятки тысяч событий
        // за установку. Шлём в окно не чаще 10 раз в секунду, иначе webview
        // занят отрисовкой и загрузка заметно медленнее.
        let mut last_install_emit = std::time::Instant::now();
        while let Ok(event) = receiver.next().await {
            let mut update: Option<ProgressPayload> = None;
            match &event {
                Event::Launch(LaunchEvent::InstallStarted { version, total_bytes }) => {
                    total = *total_bytes;
                    downloaded = 0;
                    update = Some(progress(
                        "install",
                        format!("Установка {version}…"),
                        0,
                        *total_bytes,
                    ));
                }
                Event::Launch(LaunchEvent::InstallProgress { bytes }) => {
                    downloaded = downloaded.saturating_add(*bytes);
                    let current = if total > 0 {
                        downloaded.min(total)
                    } else {
                        downloaded
                    };
                    update = Some(progress("install", "Загрузка файлов…".to_string(), current, total));
                }
                Event::Launch(LaunchEvent::InstallCompleted { version, .. }) => {
                    downloaded = total;
                    update = Some(progress(
                        "install",
                        format!("Файлы {version} готовы"),
                        1,
                        1,
                    ));
                }
                Event::Launch(LaunchEvent::Launching { version }) => {
                    update = Some(progress("launch", format!("Запуск {version}…"), 1, 1));
                }
                Event::Launch(LaunchEvent::Launched { pid, .. }) => {
                    update = Some(progress(
                        "running",
                        format!("Игра запущена (PID {pid})"),
                        1,
                        1,
                    ));
                }
                Event::Launch(LaunchEvent::NotLaunched { error, .. }) => {
                    update = Some(progress("error", format!("Ошибка запуска: {error}"), 0, 1));
                }
                Event::Launch(LaunchEvent::ProcessOutput { pid, stream, line }) => {
                    let _ = handle.emit(
                        "fluffy://log",
                        serde_json::json!({ "pid": pid, "stream": stream, "line": line }),
                    );
                }
                Event::Launch(LaunchEvent::ProcessExited { pid, exit_code }) => {
                    lock(&running).retain(|_, value| *value != *pid);
                    update = Some(progress(
                        "exited",
                        format!("Игра завершилась (код {exit_code})"),
                        1,
                        1,
                    ));
                }
                // lighty 26.11 присылает вывод игры как ConsoleOutput, а не
                // как устаревший LaunchEvent::ProcessOutput.
                Event::ConsoleOutput(output) => {
                    let stream = match output.stream {
                        ConsoleStream::Stdout => "stdout",
                        ConsoleStream::Stderr => "stderr",
                    };
                    let _ = handle.emit(
                        "fluffy://log",
                        serde_json::json!({
                            "pid": output.pid,
                            "stream": stream,
                            "line": output.line,
                        }),
                    );
                }
                Event::InstanceExited(exited) => {
                    lock(&running).retain(|_, value| *value != exited.pid);
                    let code = exited
                        .exit_code
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "?".to_string());
                    update = Some(progress(
                        "exited",
                        format!("Игра завершилась (код {code})"),
                        1,
                        1,
                    ));
                }
                Event::Java(JavaEvent::JavaNotFound { version, .. }) => {
                    update = Some(progress(
                        "java",
                        format!("Java {version} не найдена — скачиваю…"),
                        0,
                        1,
                    ));
                }
                Event::Java(JavaEvent::JavaAlreadyInstalled { version, .. }) => {
                    update = Some(progress("java", format!("Java {version} найдена"), 1, 1));
                }
                Event::Java(JavaEvent::JavaDownloadStarted { total_bytes, .. }) => {
                    total = *total_bytes;
                    update = Some(progress("java", "Скачиваю Java…".to_string(), 0, *total_bytes));
                }
                Event::Java(JavaEvent::JavaDownloadProgress { bytes }) => {
                    update = Some(progress("java", "Скачиваю Java…".to_string(), *bytes, total));
                }
                Event::Java(JavaEvent::JavaDownloadCompleted { .. }) => {
                    update = Some(progress("java", "Java скачана".to_string(), 1, 1));
                }
                Event::Loader(LoaderEvent::FetchingData { .. }) => {
                    update = Some(progress(
                        "meta",
                        "Загружаю данные загрузчика…".to_string(),
                        0,
                        1,
                    ));
                }
                _ => {}
            }

            if let Some(payload) = update {
                if payload.stage == "install"
                    && last_install_emit.elapsed() < std::time::Duration::from_millis(100)
                {
                    continue;
                }
                last_install_emit = std::time::Instant::now();
                let _ = handle.emit("fluffy://progress", payload);
            }
        }
    });
}

fn main() {
    // AppState из lighty задаёт папки данных/кэша/конфига (%APPDATA%\Fluffy).
    lighty_launcher::core::AppState::init("Fluffy")
        .expect("Не удалось инициализировать папки Fluffy");

    let store_path = lighty_launcher::core::AppState::data_dir().join("fluffy.json");
    let store = Store::load(&store_path);

    let bus = Arc::new(EventBus::new(2048));
    let running: Arc<Mutex<HashMap<String, u32>>> = Arc::new(Mutex::new(HashMap::new()));
    let launch_times: Arc<Mutex<HashMap<String, u64>>> = Arc::new(Mutex::new(HashMap::new()));
    let discord: Arc<Mutex<Option<discord::DiscordClient>>> = Arc::new(Mutex::new(None));
    let discord_client_id: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let discord_activity: Arc<Mutex<Option<DiscordActivity>>> = Arc::new(Mutex::new(None));

    let state = Fluffy {
        store: Mutex::new(store),
        store_path,
        running: running.clone(),
        launch_times: launch_times.clone(),
        launch_lock: tokio::sync::Mutex::new(()),
        bus: bus.clone(),
        http: modrinth::http_client(),
        pending_update: std::sync::Mutex::new(None),
        discord: discord.clone(),
        discord_client_id: discord_client_id.clone(),
        discord_activity: discord_activity.clone(),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state)
        .setup(move |app| {
            spawn_event_forwarder(app.handle().clone(), bus.clone(), running.clone());
            // Discord может быть запущен позже лаунчера, а статус может пропасть
            // после перезапуска — держим соединение и повторяем статус по таймеру.
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(15));
                let state = handle.state::<Fluffy>();
                let (enabled, connected) = {
                    let store = lock(&state.store);
                    (
                        store.settings.discord_rpc_enabled,
                        lock(&state.discord).is_some(),
                    )
                };
                if !enabled {
                    continue;
                }
                if !connected {
                    let _ = discord_ensure_connected(state.inner());
                    continue;
                }
                let act = lock(&state.discord_activity)
                    .clone()
                    .unwrap_or_else(DiscordActivity::launcher);
                let failed = match lock(&state.discord).as_ref() {
                    Some(client) => !act.apply(client),
                    None => false,
                };
                if failed {
                    if let Some(c) = lock(&state.discord).take() {
                        c.close();
                    }
                    *lock(&state.discord_client_id) = None;
                    discord_log(state.inner(), "соединение потеряно, переподключаюсь");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap,
            add_offline_account,
            set_active_account,
            remove_account,
            microsoft_login,
            create_instance,
            update_instance,
            delete_instance,
            select_instance,
            launch_instance,
            stop_instance,
            search_mods,
            list_mod_versions,
            install_mod,
            install_mods,
            uninstall_mod,
            remove_mod_file,
            set_mod_enabled,
            list_screenshots,
            delete_screenshot,
            read_game_log,
                         open_instance_folder,
             backup_worlds,
             latest_mc_version,
             set_autostart,
             export_settings,
             check_update,
             install_update,
             discord_sync,
             discord_default_id,
             discord_disconnect,

            list_installed_mods,
            check_mod_updates,
            explain_crash,
            install_java,
            install_modpack,
            detect_java,
            set_instance_java,
            save_settings,
            set_theme,
            list_minecraft_versions,
            list_loader_versions,
            import_mod_files,
            repair_instance,
            open_url,
            get_pc_specs,
            optimize_instance,
            search_curseforge_mods,
            list_curseforge_versions,
            install_curseforge_mod,
            install_modrinth_content,
            install_curseforge_content,
        ])
        .run(tauri::generate_context!())
        .expect("Ошибка запуска Fluffy");
}
