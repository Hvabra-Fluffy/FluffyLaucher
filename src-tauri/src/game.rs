//! Запуск игры, Java и модпаки.
//!
//! Ядро запуска — lighty-launcher: VersionBuilder + launch().run().
//! Свой пул потоков не нужен: крейт сам качает библиотеки, ассеты и моды
//! параллельно и сообщает прогресс через события.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lighty_launcher::launch::Installer;
use lighty_launcher::loaders::VersionMetaData;
use lighty_launcher::prelude::*;
use serde::Serialize;

use crate::store::{instance_dir, mods_dir, Instance};
use crate::{lock, modrinth, Fluffy};

#[derive(Debug, Clone, Serialize)]
pub struct JavaInfo {
    pub path: String,
    pub home: String,
    pub version: String,
}

fn parse_loader(name: &str) -> Result<Loader, String> {
    match name {
        "vanilla" => Ok(Loader::Vanilla),
        "fabric" => Ok(Loader::Fabric),
        "forge" => Ok(Loader::Forge),
        "neoforge" => Ok(Loader::NeoForge),
        "quilt" => Ok(Loader::Quilt),
        other => Err(format!("Неизвестный загрузчик: {other}")),
    }
}

/// Собирает VersionBuilder для сборки: свои папки, Java и модпак.
pub fn build_builder(inst: &Instance, dir: &Path) -> Result<VersionBuilder<Loader>, String> {
    let loader = parse_loader(&inst.loader)?;

    // Имя сборки = имя папки и ключ инстанса в lighty.
    let mut builder = VersionBuilder::new(
        &inst.id,
        loader,
        &inst.loader_version,
        &inst.mc_version,
    );

    // game_dirs — корень ресурсов (libraries/assets/natives), runtime_dir —
    // папка сборки (mods, saves, options.txt).
    // Ресурсы лежат в общем кэше: иначе каждая новая сборка качает те же
    // ~400 МБ от Mojang заново, и создание сборки долго «висит».
    builder.game_dirs = shared_cache_dir();
    builder.runtime_dir = dir.to_path_buf();

    // Пользовательская Java: lighty ждёт раскладку <dir>/temurin_<v>/<jdk>/bin/java.
    // Делаем junction-ссылки на выбранную JDK, чтобы не копировать сотни МБ.
    if let Some(java_path) = inst
        .java_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let java_dir = custom_java_dir(java_path)?;
        builder = builder.with_custom_java_dir(java_dir);
    }

    // .mrpack из Modrinth: lighty распаковывает overrides и качает файлы.
    if let Some(url) = inst.mrpack_url.as_deref().filter(|url| !url.is_empty()) {
        builder = builder
            .with_mod()
            .with_modrinth_modpack(url.to_string())
            .done();
    }

    Ok(builder)
}

/// Общий кэш ресурсов для всех сборок: libraries, assets, natives, client.jar.
/// Один на весь лаунчер, поэтому вторая сборка той же версии стартует сразу.
pub fn shared_cache_dir() -> PathBuf {
    let shared = lighty_launcher::core::AppState::data_dir().join("shared");
    let _ = std::fs::create_dir_all(&shared);

    // Первый запуск с общим кэшем: переносим уже скачанное из любой сборки,
    // иначе те же файлы качаются заново. Папку переносим целиком (rename),
    // без копирования — это мгновенно.
    for part in ["libraries", "assets", "natives"] {
        let dest = shared.join(part);
        if dest.exists() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(lighty_launcher::core::AppState::data_dir().join("instances")) else {
            continue;
        };
        for entry in entries.flatten() {
            let src = entry.path().join(part);
            let filled = std::fs::read_dir(&src)
                .map(|mut dir| dir.next().is_some())
                .unwrap_or(false);
            if filled && std::fs::rename(&src, &dest).is_ok() {
                break;
            }
        }
    }

    shared
}

/// Сколько раз пробуем запуск при сетевых сбоях.
const LAUNCH_ATTEMPTS: u32 = 3;

/// Текст ошибки вместе с причиной: lighty печатает только верхний уровень.
fn error_text(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(err) = source {
        let part = err.to_string();
        if !part.is_empty() && !text.contains(&part) {
            text.push_str(": ");
            text.push_str(&part);
        }
        source = err.source();
    }
    text
}

/// Сетевые сбои обычно временные: lighty ждёт соединение только 5 секунд.
/// Такие ошибки имеет смысл повторить, а не сдаваться сразу.
fn is_network_error(error: &(dyn std::error::Error + 'static)) -> bool {
    let text = error_text(error).to_ascii_lowercase();
    [
        "network error",
        "error sending request",
        "timed out",
        "timeout",
        "http error",
        "connection",
        "jre download failed",
        "dns",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

/// Куда сразу зайти при запуске (кнопка «Продолжить»).
pub enum LaunchTarget {
    Server(String),
    World(String),
}

pub async fn launch(
    state: &Fluffy,
    inst: &Instance,
    account: &crate::store::Account,
    notify: &(dyn Fn(&str) + Send + Sync),
    join: Option<LaunchTarget>,
) -> Result<u32, String> {
    // Один запуск за раз: так проще не путать PID и прогресс в UI.
    let _guard = state
        .launch_lock
        .try_lock()
        .map_err(|_| "Уже идёт запуск. Дождитесь завершения.".to_string())?;

    let (auto_update, api_key) = {
        let store = lock(&state.store);
        (
            store.settings.auto_update_mods,
            store.settings.curseforge_api_key.clone().unwrap_or_default(),
        )
    };

    // Проверяем обновления модов перед запуском. Ошибки сети не блокируют игру.
    if auto_update {
        let _ = modrinth::check_updates(&state.http, inst, true, &api_key).await;
    }

    // Offline-профиль через lighty: ник проверяется, UUID детерминированный.
    let mut auth = OfflineAuth::new(account.username.as_str());
    let profile = auth
        .authenticate(Some(state.bus.as_ref()))
        .await
        .map_err(|e| format!("Не удалось создать offline-профиль: {e}"))?;

    let dir = instance_dir(&inst.id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Не удалось создать папку сборки: {e}"))?;
    tokio::fs::create_dir_all(mods_dir(&inst.id))
        .await
        .map_err(|e| format!("Не удалось создать папку mods: {e}"))?;

    let mut builder = build_builder(inst, &dir)?;

    let xmx = format!("{}M", inst.memory_mb);
    // Aikar советует ставить Xms = Xmx, иначе сборщик мусора чаще тормозит игру.
    let xms = if inst.aikar_flags {
        xmx.clone()
    } else {
        format!("{}M", (inst.memory_mb / 2).clamp(256, 4096))
    };

    // Флаги Aikar для G1GC. Оставляем только стабильные флаги: они работают
    // без -XX:+UnlockExperimentalVMOptions на любой Java.
    const AIKAR: [(&str, &str); 11] = [
        ("XX:+ParallelRefProcEnabled", ""),
        ("XX:MaxGCPauseMillis", "200"),
        ("XX:+DisableExplicitGC", ""),
        ("XX:+AlwaysPreTouch", ""),
        ("XX:G1HeapRegionSize", "8M"),
        ("XX:G1ReservePercent", "20"),
        ("XX:G1HeapWastePercent", "5"),
        ("XX:G1MixedGCCountTarget", "4"),
        ("XX:InitiatingHeapOccupancyPercent", "15"),
        ("XX:SurvivorRatio", "32"),
        ("XX:MaxTenuringThreshold", "1"),
    ];

    // Сеть может оборваться на запросе к Mojang или Fabric. Повторяем
    // запуск: уже скачанные файлы lighty пропускает.
    let mut attempt = 1;
    loop {
        let mut jvm = builder
            .launch(&profile, JavaDistribution::Temurin)
            .with_jvm_options()
            .set("Xmx", xmx.clone())
            .set("Xms", xms.clone())
            .set("XX:+UseG1GC", "");
        if inst.aikar_flags {
            for (key, value) in AIKAR {
                jvm = jvm.set(key, value);
            }
            jvm = jvm
                .set("Dusing.aikars.flags", "https://mcflags.emc.gs")
                .set("Daikars.new.flags", "true");
        }

        let mut launcher = jvm.done();
        if let Some(target) = join.as_ref() {
            // Быстрый вход: Minecraft сам заходит на сервер или в мир.
            let mut args = launcher.with_arguments();
            args = match target {
                LaunchTarget::Server(address) => {
                    args.set("quickPlayMultiplayer", address.clone())
                }
                LaunchTarget::World(name) => {
                    args.set("quickPlaySingleplayer", name.clone())
                }
            };
            launcher = args.done();
        }
        let result = launcher.with_event_bus(state.bus.as_ref()).run().await;

        match result {
            Ok(()) => break,
            Err(error) if attempt < LAUNCH_ATTEMPTS && is_network_error(&error) => {
                attempt += 1;
                notify(&format!(
                    "Сеть недоступна. Повтор {attempt} из {LAUNCH_ATTEMPTS}…"
                ));
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(error) => {
                return Err(format!(
                    "Не удалось запустить Minecraft: {}",
                    error_text(&error)
                ))
            }
        }
    }

    let pid = builder
        .get_pid()
        .ok_or_else(|| "JVM запущен, но PID не получен.".to_string())?;
    lock(&state.running).insert(inst.id.clone(), pid);
    Ok(pid)
}

/// Повторно скачивает недостающие/повреждённые файлы сборки без запуска игры.
pub async fn repair(
    state: &Fluffy,
    inst: &Instance,
    notify: &(dyn Fn(&str) + Send + Sync),
) -> Result<(), String> {
    let dir = instance_dir(&inst.id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Не удалось создать папку сборки: {e}"))?;
    tokio::fs::create_dir_all(mods_dir(&inst.id))
        .await
        .map_err(|e| format!("Не удалось создать папку mods: {e}"))?;

    let builder = build_builder(inst, &dir)?;
    notify("Загружаю данные загрузчика…");
    let metadata = builder
        .get_metadata()
        .await
        .map_err(|e| format!("Не удалось получить данные загрузчика: {e}"))?;

    let version = match metadata.as_ref() {
        VersionMetaData::Version(version) => version,
        _ => return Err("Не удалось связать сборку с версией Minecraft.".to_string()),
    };

    // Java нужна для корректной проверки; при отсутствии скачиваем.
    let java_version = version.java_version.major_version;
    if lighty_launcher::java::jre_downloader::find_java_binary(
        builder.java_dirs(),
        &JavaDistribution::Temurin,
        &java_version,
    )
    .await
    .is_err()
    {
        notify("Скачиваю Java…");
        lighty_launcher::java::jre_downloader::jre_download(
            builder.java_dirs(),
            &JavaDistribution::Temurin,
            &java_version,
            |_current, _total| {},
            Some(state.bus.as_ref()),
        )
        .await
        .map_err(|e| format!("Не удалось скачать Java: {e}"))?;
    }

    notify("Проверяю файлы сборки…");
    builder
        .install(version, Some(state.bus.as_ref()))
        .await
        .map_err(|e| format!("Не удалось починить сборку: {e}"))?;
    Ok(())
}

/// Скачивает Temurin под версию Java этой сборки.
pub async fn install_java(
    state: &Fluffy,
    inst: &Instance,
    notify: &(dyn Fn(&str) + Send + Sync),
) -> Result<String, String> {
    let dir = instance_dir(&inst.id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Не удалось создать папку сборки: {e}"))?;
    let builder = build_builder(inst, &dir)?;
    notify("Смотрю, какая Java нужна…");
    let metadata = builder
        .get_metadata()
        .await
        .map_err(|e| format!("Не удалось получить данные версии: {e}"))?;
    let major = match metadata.as_ref() {
        VersionMetaData::Version(version) => version.java_version.major_version,
        _ => return Err("Не удалось определить нужную версию Java.".to_string()),
    };
    notify(&format!("Скачиваю Java {major}…"));
    lighty_launcher::java::jre_downloader::jre_download(
        builder.java_dirs(),
        &JavaDistribution::Temurin,
        &major,
        |_current, _total| {},
        Some(state.bus.as_ref()),
    )
    .await
    .map_err(|e| format!("Не удалось скачать Java: {e}"))?;
    Ok(format!("Java {major} скачана."))
}

pub async fn stop(state: &Fluffy, inst: &Instance) -> Result<(), String> {
    let pid = lock(&state.running)
        .get(&inst.id)
        .copied()
        .ok_or_else(|| "Эта сборка сейчас не запущена.".to_string())?;

    let dir = instance_dir(&inst.id);
    let builder = build_builder(inst, &dir)?;
    builder
        .close_instance(pid)
        .await
        .map_err(|e| format!("Не удалось остановить игру: {e}"))?;
    lock(&state.running).remove(&inst.id);
    Ok(())
}

/// Импорт .mrpack: сохраняет источник в сборке и сразу ставит файлы.
pub async fn install_modpack(
    state: &Fluffy,
    inst: &Instance,
    url: &str,
) -> Result<(), String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Нужна ссылка на .mrpack из Modrinth (https://...).".to_string());
    }

    let dir = instance_dir(&inst.id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Не удалось создать папку сборки: {e}"))?;

    let mut builder = build_builder(inst, &dir)?;
    builder = builder
        .with_mod()
        .with_modrinth_modpack(url.to_string())
        .done();

    let metadata = builder
        .get_metadata()
        .await
        .map_err(|e| format!("Не удалось получить данные загрузчика: {e}"))?;

    if let VersionMetaData::Version(version) = metadata.as_ref() {
        builder
            .install(version, Some(state.bus.as_ref()))
            .await
            .map_err(|e| format!("Не удалось установить модпак: {e}"))?;
    } else {
        return Err("Модпак не удалось связать с версией Minecraft.".to_string());
    }

    Ok(())
}

/// Путь к JDK: папка JDK или ...\bin\java.exe.
pub fn java_home_from_path(path: &Path) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    if path.is_file() {
        let name = path.file_name()?.to_string_lossy();
        if name.eq_ignore_ascii_case(exe) {
            return path.parent()?.parent().map(|home| home.to_path_buf());
        }
        return None;
    }
    if path.join("bin").join(exe).is_file() {
        return Some(path.to_path_buf());
    }
    None
}

/// Готовит папку-раскладку для lighty и junction-ссылки на выбранную JDK.
fn custom_java_dir(java_path: &str) -> Result<PathBuf, String> {
    let raw = PathBuf::from(java_path.trim());
    let home = java_home_from_path(&raw).ok_or_else(|| {
        format!(
            "Не похоже на JDK: {}. Укажите папку JDK или bin\\java.exe.",
            raw.display()
        )
    })?;

    // Свой корень на каждый путь: при смене Java старые ссылки не мешают.
    let links = java_links_root(&home);
    for name in ["temurin", "zulu"] {
        for major in [8u8, 11, 16, 17, 21, 25] {
            let link = links.join(format!("{name}_{major}")).join("jdk");
            if !link.exists() {
                link_dir(&link, &home)?;
            }
        }
    }
    Ok(links)
}

fn java_links_root(java_home: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    java_home
        .to_string_lossy()
        .to_ascii_lowercase()
        .hash(&mut hasher);
    lighty_launcher::core::AppState::data_dir()
        .join("java-links")
        .join(format!("{:x}", hasher.finish()))
}

fn link_dir(link: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку ссылок Java: {e}"))?;
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let status = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link.as_os_str())
            .arg(target.as_os_str())
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("Не удалось создать ссылку на Java: {e}"))?;
        if !status.success() {
            return Err(format!(
                "Не удалось создать ссылку {} → {}",
                link.display(),
                target.display()
            ));
        }
    }

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
            .map_err(|e| format!("Не удалось создать ссылку на Java: {e}"))?;
    }

    Ok(())
}

/// Автодетект установленных Java: JAVA_HOME, PATH и типовые папки.
pub async fn detect_java() -> Vec<JavaInfo> {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(home) = std::env::var_os("JAVA_HOME") {
        candidates.push(PathBuf::from(home).join("bin").join(exe));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                candidates.push(candidate);
            }
        }
    }
    for base in java_bases() {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let candidate = entry.path().join("bin").join(exe);
            if candidate.is_file() {
                candidates.push(candidate);
            }
        }
    }

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut unique: Vec<PathBuf> = Vec::new();
    for candidate in candidates {
        let key = std::fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
        if seen.insert(key) {
            unique.push(candidate);
        }
        if unique.len() >= 24 {
            break;
        }
    }

    let mut listed: Vec<JavaInfo> = Vec::new();
    for path in unique {
        if let Some(info) = probe_java(&path).await {
            listed.push(info);
        }
    }
    listed.sort_by(|a, b| a.version.cmp(&b.version));
    listed.dedup_by(|a, b| a.home.eq_ignore_ascii_case(&b.home));
    listed
}

fn java_bases() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    #[cfg(windows)]
    {
        for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(env_key) {
                let root = PathBuf::from(root);
                for sub in [
                    "Java",
                    "Eclipse Adoptium",
                    "Microsoft",
                    "Zulu",
                    "BellSoft",
                    "Amazon Corretto",
                    "IBM",
                    "Semeru",
                ] {
                    bases.push(root.join(sub));
                }
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let programs = PathBuf::from(local).join("Programs");
            for sub in ["Eclipse Adoptium", "Microsoft", "Zulu", "BellSoft"] {
                bases.push(programs.join(sub));
            }
        }
    }
    #[cfg(not(windows))]
    {
        bases.push(PathBuf::from("/usr/lib/jvm"));
        bases.push(PathBuf::from("/Library/Java/JavaVirtualMachines"));
    }
    bases
}

async fn probe_java(path: &Path) -> Option<JavaInfo> {
    let mut command = tokio::process::Command::new(path);
    command.arg("-XshowSettings:properties").arg("-version");
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);

    let output = tokio::time::timeout(Duration::from_secs(6), command.output())
        .await
        .ok()?
        .ok()?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let version = parse_property(&text, "java.version").unwrap_or_else(|| "unknown".to_string());
    let home = parse_property(&text, "java.home").unwrap_or_else(|| {
        path.parent()
            .and_then(|bin| bin.parent())
            .map(|home| home.to_string_lossy().to_string())
            .unwrap_or_default()
    });
    if !output.status.success() && version == "unknown" {
        return None;
    }
    Some(JavaInfo {
        path: path.to_string_lossy().to_string(),
        home,
        version,
    })
}

fn parse_property(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix(key)?;
        let value = rest.strip_prefix(" = ")?;
        Some(value.trim().to_string())
    })
}
