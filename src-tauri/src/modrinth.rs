//! Клиент Modrinth API v2: поиск модов, версии, загрузка и проверка обновлений.
//!
//! Modrinth требует уникальный User-Agent в каждом запросе, иначе
//! запросы блокируются. Формат: `Fluffy/<version> (artemsagaten@gmail.com)`.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::store::{mods_dir, now_secs, Instance};

/// Официальное требование Modrinth: уникальный User-Agent.
pub const USER_AGENT: &str = concat!(
    "Fluffy/",
    env!("CARGO_PKG_VERSION"),
    " (artemsagaten@gmail.com)"
);

const API: &str = "https://api.modrinth.com/v2";

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub follows: u64,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    hits: Vec<SearchHit>,
}

#[derive(Debug, Deserialize)]
struct Project {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    project_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Version {
    id: String,
    #[serde(default)]
    version_number: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    date_published: String,
    #[serde(default)]
    files: Vec<VersionFile>,
}

#[derive(Debug, Clone, Deserialize)]
struct VersionFile {
    url: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    hashes: Hashes,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Hashes {
    #[serde(default)]
    sha1: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionSummary {
    pub id: String,
    pub name: String,
    pub version_number: String,
    pub date_published: String,
    pub filename: String,
    pub size: u64,
}

/// Установленный мод — запись в `fluffy-mods.json` сборки.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledMod {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub version_id: String,
    pub version_number: String,
    pub filename: String,
    pub sha1: String,
    pub installed_at: u64,
    /// Размер файла на диске; заполняется при чтении списка.
    #[serde(default)]
    pub size_bytes: u64,
    /// Откуда мод: "modrinth" или "curseforge".
    #[serde(default = "default_source")]
    pub source: String,
}

fn default_source() -> String {
    "modrinth".to_string()
}

/// Результат проверки обновлений.
#[derive(Debug, Clone, Serialize)]
pub struct ModUpdate {
    pub project_id: String,
    pub title: String,
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub missing: bool,
    pub applied: bool,
    pub error: Option<String>,
    /// Идентификатор последней версии — нужен для установки, в UI не показываем.
    #[serde(skip)]
    pub latest_version_id: Option<String>,
}

pub fn mods_allowed_loader(loader: &str) -> bool {
    matches!(loader, "fabric" | "quilt" | "forge" | "neoforge")
}

pub fn mods_allowed(inst: &Instance) -> bool {
    mods_allowed_loader(&inst.loader)
}

fn loader_filter(loader: &str) -> Vec<&'static str> {
    match loader {
        "fabric" => vec!["fabric"],
        // Многие Fabric-моды работают и на Quilt — разрешаем оба фильтра.
        "quilt" => vec!["quilt", "fabric"],
        "forge" => vec!["forge"],
        "neoforge" => vec!["neoforge"],
        _ => vec![],
    }
}

/// Поиск проектов Modrinth, совместимых с версией и (для модов/модпаков) загрузчиком.
pub async fn search(
    http: &reqwest::Client,
    mc_version: &str,
    loader: &str,
    query: &str,
    offset: u32,
    limit: u32,
    sort: &str,
    project_type: &str,
) -> Result<Vec<SearchHit>, String> {
    let project_type = if project_type.is_empty() {
        "mod"
    } else {
        project_type
    };
    let needs_modded = matches!(project_type, "mod" | "modpack");
    if needs_modded && !mods_allowed_loader(loader) {
        return Err(
            "Для модов и сборок нужна сборка с Fabric, Quilt, Forge или NeoForge."
                .to_string(),
        );
    }

    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{project_type}")]];
    if !mc_version.is_empty() {
        facets.push(vec![format!("versions:{}", mc_version)]);
    }
    // Загрузчик важен только для модов и модпаков.
    if needs_modded {
        let loaders = loader_filter(loader);
        if !loaders.is_empty() {
            facets.push(
                loaders
                    .iter()
                    .map(|l| format!("categories:{l}"))
                    .collect(),
            );
        }
    }
    let facets = serde_json::to_string(&facets)
        .map_err(|e| format!("Не удалось собрать фильтр Modrinth: {e}"))?;

    // Modrinth принимает только известные индексы сортировки.
    let index = match sort {
        "downloads" | "follows" | "newest" | "updated" | "relevance" => sort,
        _ => "relevance",
    };
    let params = vec![
        ("query", query.to_string()),
        ("limit", limit.to_string()),
        ("offset", offset.to_string()),
        ("index", index.to_string()),
        ("facets", facets),
    ];
    let response: SearchResponse = get_json(http, format!("{API}/search"), &params).await?;
    Ok(response.hits)
}

/// Все версии проекта, отфильтрованные по MC-версии и (если нужно) загрузчику.
async fn fetch_versions(
    http: &reqwest::Client,
    inst: &Instance,
    project_id: &str,
    apply_loader: bool,
) -> Result<Vec<Version>, String> {
    let project_id = safe_id(project_id)?;
    let mut params: Vec<(&str, String)> = Vec::new();
    if !inst.mc_version.is_empty() {
        params.push((
            "game_versions",
            serde_json::to_string(&vec![inst.mc_version.clone()]).unwrap_or_default(),
        ));
    }
    if apply_loader {
        let loaders = loader_filter(&inst.loader);
        if !loaders.is_empty() {
            params.push((
                "loaders",
                serde_json::to_string(&loaders).unwrap_or_default(),
            ));
        }
    }

    let mut versions: Vec<Version> = get_json(
        http,
        format!("{API}/project/{project_id}/version"),
        &params,
    )
    .await?;
    // API отдаёт новые версии первыми, но сортируем сами — надёжнее.
    versions.sort_by(|a, b| b.date_published.cmp(&a.date_published));
    Ok(versions)
}

pub async fn list_versions(
    http: &reqwest::Client,
    inst: &Instance,
    project_id: &str,
    apply_loader: bool,
) -> Result<Vec<VersionSummary>, String> {
    let versions = fetch_versions(http, inst, project_id, apply_loader).await?;
    Ok(versions
        .iter()
        .filter_map(|v| {
            primary_file(v).map(|file| VersionSummary {
                id: v.id.clone(),
                name: if v.name.is_empty() {
                    v.version_number.clone()
                } else {
                    v.name.clone()
                },
                version_number: v.version_number.clone(),
                date_published: v.date_published.clone(),
                filename: file.filename.clone(),
                size: file.size,
            })
        })
        .collect())
}

async fn latest_compatible(
    http: &reqwest::Client,
    inst: &Instance,
    project_id: &str,
    apply_loader: bool,
) -> Result<Version, String> {
    let versions = fetch_versions(http, inst, project_id, apply_loader).await?;
    versions
        .into_iter()
        .find(|v| primary_file(v).is_some())
        .ok_or_else(|| {
            format!(
                "Нет версии, совместимой с Minecraft {} и загрузчиком {}.",
                inst.mc_version, inst.loader
            )
        })
}

/// Ставит мод (последнюю подходящую версию или выбранную вручную).
pub async fn install_mod(
    http: &reqwest::Client,
    inst: &Instance,
    project_id: &str,
    version_id: Option<&str>,
) -> Result<InstalledMod, String> {
    let record = install_one(http, inst, project_id, version_id).await?;
    upsert_mods(inst, vec![record.clone()]).await?;
    Ok(record)
}

/// Скачивает один мод и кладёт файл в mods/, но не трогает список модов.
/// Так параллельная установка не гоняется за один и тот же JSON.
async fn install_one(
    http: &reqwest::Client,
    inst: &Instance,
    project_id: &str,
    version_id: Option<&str>,
) -> Result<InstalledMod, String> {
    let project_id = safe_id(project_id)?;
    let project: Project = get_json(http, format!("{API}/project/{project_id}"), &[]).await?;
    if let Some(kind) = project.project_type.as_deref() {
        if kind != "mod" {
            return Err(format!(
                "«{}» — это {kind}, а не мод. Поддерживаются только моды.",
                project.title
            ));
        }
    }

    let version = match version_id {
        Some(id) => {
            let id = safe_id(id)?;
            get_json::<Version>(http, format!("{API}/version/{id}"), &[]).await?
        }
        None => latest_compatible(http, inst, &project_id, true).await?,
    };

    let file = primary_file(&version)
        .ok_or_else(|| "У выбранной версии нет файлов для скачивания.".to_string())?
        .clone();
    let filename = safe_filename(&file.filename)?;
    let dest = mods_dir(&inst.id).join(&filename);
    let sha1 = download_file(http, &file.url, &dest, file.hashes.sha1.as_deref()).await?;

    let record = InstalledMod {
        project_id: project_id.clone(),
        slug: if project.slug.is_empty() {
            project_id.clone()
        } else {
            project.slug
        },
        title: if project.title.is_empty() {
            filename.clone()
        } else {
            project.title
        },
        icon_url: project.icon_url,
        version_id: version.id,
        version_number: version.version_number,
        filename,
        sha1,
        installed_at: now_secs(),
        size_bytes: file.size,
        source: "modrinth".to_string(),
    };
    Ok(record)
}

/// Параллельная установка нескольких модов из Modrinth.
/// Пул потоков не создаём: задачи живут на async-рантайме,
/// а общий лимит одновременных загрузок ограничен семафором.
pub async fn install_many(
    http: &reqwest::Client,
    inst: &Instance,
    projects: Vec<String>,
) -> Result<Vec<InstalledMod>, String> {
    if projects.is_empty() {
        return Err("Не выбрано ни одного мода.".to_string());
    }
    let semaphore = Arc::new(Semaphore::new(6));
    let mut set: JoinSet<Result<InstalledMod, String>> = JoinSet::new();

    for project in projects {
        let http = http.clone();
        let inst = inst.clone();
        let semaphore = semaphore.clone();
        set.spawn(async move {
            let _permit = semaphore
                .acquire()
                .await
                .map_err(|_| "Не удалось запустить загрузку мода.".to_string())?;
            install_one(&http, &inst, &project, None).await
        });
    }

    let mut installed = Vec::new();
    let mut errors = Vec::new();
    while let Some(result) = set.join_next().await {
        match result {
            Ok(Ok(record)) => installed.push(record),
            Ok(Err(error)) => errors.push(error),
            Err(error) => errors.push(error.to_string()),
        }
    }

    // Записываем список модов один раз, после всех загрузок.
    if !installed.is_empty() {
        upsert_mods(inst, installed.clone()).await?;
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    Ok(installed)
}

pub async fn uninstall_mod(inst: &Instance, project_id: &str) -> Result<(), String> {
    let mut mods = read_mods(inst).await?;
    let Some(pos) = mods.iter().position(|m| m.project_id == project_id) else {
        return Err("Мод не найден в сборке.".to_string());
    };
    let removed = mods.remove(pos);
    let path = mods_dir(&inst.id).join(safe_filename(&removed.filename)?);
    let _ = tokio::fs::remove_file(path).await;
    write_mods(inst, &mods).await
}

/// Проверка обновлений: сравниваем SHA1 локального файла с SHA1
/// последней подходящей версии на Modrinth.
pub async fn check_updates(
    http: &reqwest::Client,
    inst: &Instance,
    apply: bool,
    api_key: &str,
) -> Result<Vec<ModUpdate>, String> {
    let mods = read_mods(inst).await?;
    if mods.is_empty() {
        return Ok(Vec::new());
    }

    // Куда ставить обновление: источник хранится в записи мода.
    let sources: std::collections::HashMap<String, String> = mods
        .iter()
        .map(|item| (item.project_id.clone(), item.source.clone()))
        .collect();

    let semaphore = Arc::new(Semaphore::new(8));
    let mut set: JoinSet<ModUpdate> = JoinSet::new();

    for installed in mods {
        let http = http.clone();
        let inst = inst.clone();
        let semaphore = semaphore.clone();
        let api_key = api_key.to_string();
        set.spawn(async move {
            let _permit = match semaphore.acquire().await {
                Ok(permit) => permit,
                Err(_) => {
                    return ModUpdate {
                        project_id: installed.project_id.clone(),
                        title: installed.title.clone(),
                        current_version: installed.version_number.clone(),
                        latest_version: installed.version_number.clone(),
                        update_available: false,
                        missing: false,
                        applied: false,
                        error: Some("Не удалось проверить обновление.".to_string()),
                        latest_version_id: None,
                    }
                }
            };

            let local =
                file_sha1(&mods_dir(&inst.id).join(&installed.filename.clone())).await;
            let missing = local.is_err();

            // Моды CurseForge проверяются по номеру файла, а не по SHA1.
            if installed.source.eq_ignore_ascii_case("curseforge") {
                return match crate::curseforge::check_update(&http, &inst, &installed, &api_key)
                    .await
                {
                    Ok(Some((latest_id, latest_name))) => ModUpdate {
                        project_id: installed.project_id.clone(),
                        title: installed.title.clone(),
                        current_version: installed.version_number.clone(),
                        latest_version: latest_name,
                        update_available: true,
                        missing,
                        applied: false,
                        error: None,
                        latest_version_id: Some(latest_id),
                    },
                    Ok(None) => ModUpdate {
                        project_id: installed.project_id.clone(),
                        title: installed.title.clone(),
                        current_version: installed.version_number.clone(),
                        latest_version: installed.version_number.clone(),
                        update_available: missing,
                        missing,
                        applied: false,
                        error: None,
                        latest_version_id: None,
                    },
                    Err(error) => ModUpdate {
                        project_id: installed.project_id.clone(),
                        title: installed.title.clone(),
                        current_version: installed.version_number.clone(),
                        latest_version: installed.version_number.clone(),
                        update_available: false,
                        missing,
                        applied: false,
                        error: Some(error),
                        latest_version_id: None,
                    },
                };
            }

            match latest_compatible(&http, &inst, &installed.project_id, true).await {
                Ok(version) => {
                    let latest_sha = primary_file(&version)
                        .and_then(|file| file.hashes.sha1.clone());
                    let available = match (&local, &latest_sha) {
                        (Ok(local), Some(latest)) => !local.eq_ignore_ascii_case(latest),
                        (Err(_), _) => true,
                        _ => false,
                    };
                    ModUpdate {
                        project_id: installed.project_id.clone(),
                        title: installed.title.clone(),
                        current_version: installed.version_number.clone(),
                        latest_version: version.version_number.clone(),
                        update_available: available,
                        missing,
                        applied: false,
                        error: None,
                        latest_version_id: Some(version.id),
                    }
                }
                Err(error) => ModUpdate {
                    project_id: installed.project_id.clone(),
                    title: installed.title.clone(),
                    current_version: installed.version_number.clone(),
                    latest_version: installed.version_number.clone(),
                    update_available: false,
                    missing,
                    applied: false,
                    error: Some(error),
                    latest_version_id: None,
                },
            }
        });
    }

    let mut updates = Vec::new();
    while let Some(result) = set.join_next().await {
        if let Ok(update) = result {
            updates.push(update);
        }
    }

    // Молчаливое обновление (настройка «обновлять автоматически»).
    if apply {
        for update in updates.iter_mut() {
            if !update.update_available {
                continue;
            }
            let Some(version_id) = update.latest_version_id.clone() else {
                continue;
            };
            let curseforge = sources
                .get(&update.project_id)
                .map(|source| source.eq_ignore_ascii_case("curseforge"))
                .unwrap_or(false);
            let result = if curseforge {
                match (
                    update.project_id.parse::<u32>(),
                    version_id.parse::<u32>(),
                ) {
                    (Ok(mod_id), Ok(file_id)) => {
                        crate::curseforge::install_file(http, inst, mod_id, file_id, api_key)
                            .await
                            .map(|_| ())
                    }
                    _ => Err("Некорректный ID мода CurseForge.".to_string()),
                }
            } else {
                install_mod(http, inst, &update.project_id, Some(&version_id))
                    .await
                    .map(|_| ())
            };
            match result {
                Ok(_) => {
                    update.applied = true;
                    update.update_available = false;
                    update.current_version = update.latest_version.clone();
                }
                Err(error) => update.error = Some(error),
            }
        }
    }

    updates.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(updates)
}

/// Ставит ресурс-пак из Modrinth: качает файл в папку resourcepacks.
pub async fn install_resourcepack(
    http: &reqwest::Client,
    inst: &Instance,
    project_id: &str,
    version_id: Option<&str>,
) -> Result<String, String> {
    let project_id = safe_id(project_id)?;
    let project: Project = get_json(http, format!("{API}/project/{project_id}"), &[]).await?;
    if let Some(kind) = project.project_type.as_deref() {
        if kind != "resourcepack" {
            return Err(format!(
                "«{}» — это {kind}, а не ресурс-пак.",
                project.title
            ));
        }
    }

    let version = match version_id {
        Some(id) => {
            let id = safe_id(id)?;
            get_json::<Version>(http, format!("{API}/version/{id}"), &[]).await?
        }
        None => latest_compatible(http, inst, &project_id, false).await?,
    };
    let file = primary_file(&version)
        .ok_or_else(|| "У выбранной версии нет файлов для скачивания.".to_string())?
        .clone();
    let filename = safe_filename(&file.filename)?;
    let dest = crate::store::resourcepacks_dir(&inst.id).join(&filename);
    download_file(http, &file.url, &dest, file.hashes.sha1.as_deref()).await?;
    Ok(filename)
}

/// Ставит дата-пак из Modrinth: качает файл в папку datapacks.
pub async fn install_datapack(
    http: &reqwest::Client,
    inst: &Instance,
    project_id: &str,
    version_id: Option<&str>,
) -> Result<String, String> {
    let project_id = safe_id(project_id)?;
    let project: Project = get_json(http, format!("{API}/project/{project_id}"), &[]).await?;
    if let Some(kind) = project.project_type.as_deref() {
        if kind != "datapack" {
            return Err(format!(
                "«{}» — это {kind}, а не дата-пак.",
                project.title
            ));
        }
    }

    let version = match version_id {
        Some(id) => {
            let id = safe_id(id)?;
            get_json::<Version>(http, format!("{API}/version/{id}"), &[]).await?
        }
        None => latest_compatible(http, inst, &project_id, false).await?,
    };
    let file = primary_file(&version)
        .ok_or_else(|| "У выбранной версии нет файлов для скачивания.".to_string())?
        .clone();
    let filename = safe_filename(&file.filename)?;
    let dest = crate::store::datapacks_dir(&inst.id).join(&filename);
    download_file(http, &file.url, &dest, file.hashes.sha1.as_deref()).await?;
    Ok(filename)
}

/// Возвращает прямую ссылку на .mrpack выбранного модпака Modrinth.
/// Если `version_id` задан — берёт именно эту версию, иначе последнюю совместимую.
pub async fn get_modpack_url(
    http: &reqwest::Client,
    inst: &Instance,
    project_id: &str,
    version_id: Option<&str>,
) -> Result<String, String> {
    let project_id = safe_id(project_id)?;
    let project: Project = get_json(http, format!("{API}/project/{project_id}"), &[]).await?;
    if let Some(kind) = project.project_type.as_deref() {
        if kind != "modpack" {
            return Err(format!(
                "«{}» — это {kind}, а не сборка.",
                project.title
            ));
        }
    }
    let version = match version_id {
        Some(id) => {
            let id = safe_id(id)?;
            get_json::<Version>(http, format!("{API}/version/{id}"), &[]).await?
        }
        None => latest_compatible(http, inst, &project_id, false).await?,
    };
    let file = primary_file(&version)
        .ok_or_else(|| "У выбранной версии нет файлов для скачивания.".to_string())?;
    Ok(file.url.clone())
}

pub async fn read_mods(inst: &Instance) -> Result<Vec<InstalledMod>, String> {
    let path = mods_file(inst);
    match tokio::fs::read(&path).await {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("Файл списка модов повреждён: {e}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("Не удалось прочитать список модов: {error}")),
    }
}

/// Полный список модов сборки: записи из `fluffy-mods.json` плюс любые
/// jar-файлы в `mods/`, которые поставил модпак или пользователь вручную.
pub async fn list_installed(inst: &Instance) -> Result<Vec<InstalledMod>, String> {
    let tracked = read_mods(inst).await?;
    let dir = mods_dir(&inst.id);
    let mut seen = HashSet::new();
    let mut mods = Vec::new();

    // Запись без файла на диске не показываем: список должен отражать реальность.
    // Отключённый мод лежит как `<имя>.jar.disabled` — показываем его тоже.
    for item in tracked {
        if !seen.insert(item.filename.clone()) {
            continue;
        }
        let Some((name, size)) = jar_on_disk(&dir, &item.filename).await else {
            continue;
        };
        let mut item = item;
        item.filename = name;
        item.size_bytes = size;
        mods.push(item);
    }

    // Всё остальное в mods/ — тоже моды сборки, пусть и без метаданных.
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".jar") || lower.ends_with(".jar.disabled")) {
                continue;
            }
            if !seen.insert(name.clone()) {
                continue;
            }
            let size = entry.metadata().await.map(|meta| meta.len()).unwrap_or(0);
            let title = name
                .trim_end_matches(".disabled")
                .trim_end_matches(".jar")
                .to_string();
            mods.push(InstalledMod {
                project_id: String::new(),
                slug: String::new(),
                title,
                icon_url: None,
                version_id: String::new(),
                version_number: String::new(),
                filename: name,
                sha1: String::new(),
                installed_at: 0,
                size_bytes: size,
                source: "modrinth".to_string(),
            });
        }
    }

    mods.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(mods)
}

/// Находит jar на диске: обычный или отключённый (`.jar.disabled`).
async fn jar_on_disk(dir: &Path, filename: &str) -> Option<(String, u64)> {
    let base = filename.trim_end_matches(".disabled");
    let name = safe_filename(base).ok()?;
    for candidate in [name.clone(), format!("{name}.disabled")] {
        if let Ok(meta) = tokio::fs::metadata(dir.join(&candidate)).await {
            if meta.is_file() {
                return Some((candidate, meta.len()));
            }
        }
    }
    None
}

/// Включает или отключает мод, переименовывая файл (`.jar` ⇄ `.jar.disabled`).
pub async fn set_mod_enabled(
    inst: &Instance,
    filename: &str,
    enabled: bool,
) -> Result<(), String> {
    let base = filename.trim_end_matches(".disabled");
    let base = safe_filename(base)?;
    let dir = mods_dir(&inst.id);
    let active = dir.join(&base);
    let disabled = dir.join(format!("{base}.disabled"));
    if enabled {
        if tokio::fs::metadata(&active).await.is_ok() {
            return Ok(());
        }
        tokio::fs::rename(&disabled, &active)
            .await
            .map_err(|e| format!("Не удалось включить мод: {e}"))?;
    } else {
        if tokio::fs::metadata(&disabled).await.is_ok() {
            return Ok(());
        }
        tokio::fs::rename(&active, &disabled)
            .await
            .map_err(|e| format!("Не удалось отключить мод: {e}"))?;
    }
    Ok(())
}

/// Удаляет jar из `mods/` и связанную запись, даже если мод ставил не Fluffy.
pub async fn remove_mod_file(inst: &Instance, filename: &str) -> Result<(), String> {
    let name = safe_filename(filename.trim_end_matches(".disabled"))?;
    let dir = mods_dir(&inst.id);
    let path = dir.join(&name);
    let disabled_path = dir.join(format!("{name}.disabled"));
    let target = if tokio::fs::metadata(&path).await.is_ok() {
        path
    } else if tokio::fs::metadata(&disabled_path).await.is_ok() {
        disabled_path
    } else {
        return Err("Файл мода не найден.".to_string());
    };
    tokio::fs::remove_file(&target)
        .await
        .map_err(|e| format!("Не удалось удалить мод: {e}"))?;
    let current = read_mods(inst).await.unwrap_or_default();
    let filtered: Vec<InstalledMod> = current
        .into_iter()
        .filter(|item| item.filename != name)
        .collect();
    write_mods(inst, &filtered).await
}

async fn write_mods(inst: &Instance, mods: &[InstalledMod]) -> Result<(), String> {
    let path = mods_file(inst);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Не удалось создать папку сборки: {e}"))?;
    }
    let json = serde_json::to_vec_pretty(mods)
        .map_err(|e| format!("Не удалось сериализовать список модов: {e}"))?;
    tokio::fs::write(path, json)
        .await
        .map_err(|e| format!("Не удалось сохранить список модов: {e}"))
}

pub async fn upsert_mods(inst: &Instance, records: Vec<InstalledMod>) -> Result<(), String> {
    let mut current = read_mods(inst).await?;
    for record in records {
        if let Some(existing) = current
            .iter_mut()
            .find(|m| m.project_id == record.project_id)
        {
            // Имя файла могло измениться после обновления — старый удаляем.
            if existing.filename != record.filename {
                if let Ok(name) = safe_filename(&existing.filename) {
                    let _ = tokio::fs::remove_file(mods_dir(&inst.id).join(name)).await;
                }
            }
            *existing = record;
        } else {
            current.push(record);
        }
    }
    write_mods(inst, &current).await
}

fn mods_file(inst: &Instance) -> std::path::PathBuf {
    crate::store::instance_dir(&inst.id).join("fluffy-mods.json")
}

fn primary_file(version: &Version) -> Option<&VersionFile> {
    version
        .files
        .iter()
        .find(|file| file.primary)
        .or_else(|| version.files.first())
}

async fn download_file(
    http: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha1: Option<&str>,
) -> Result<String, String> {
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Не удалось скачать файл мода: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("Modrinth CDN вернул {status} при скачивании мода."));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Не удалось прочитать файл мода: {e}"))?;

    let actual = sha1_hex(&bytes);
    if let Some(expected) = expected_sha1 {
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "Файл повреждён: SHA1 не совпал (ожидался {expected})."
            ));
        }
    }

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Не удалось создать папку mods: {e}"))?;
    }
    tokio::fs::write(dest, &bytes)
        .await
        .map_err(|e| format!("Не удалось сохранить мод: {e}"))?;
    Ok(actual)
}

pub async fn file_sha1(path: &Path) -> Result<String, String> {
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|e| format!("Не удалось прочитать {}: {e}", path.display()))?;
    Ok(sha1_hex(&bytes))
}

fn sha1_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let digest = Sha1::digest(bytes);
    let mut out = String::with_capacity(40);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn safe_id(id: &str) -> Result<String, String> {
    let id = id.trim();
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Некорректный идентификатор проекта Modrinth.".to_string());
    }
    Ok(id.to_string())
}

fn safe_filename(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 180 {
        return Err("Некорректное имя файла мода.".to_string());
    }
    let candidate = Path::new(name)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if candidate != name || candidate.starts_with('.') {
        return Err("Некорректное имя файла мода.".to_string());
    }
    Ok(candidate.to_string())
}

async fn get_json<T: DeserializeOwned>(
    http: &reqwest::Client,
    url: String,
    params: &[(&str, String)],
) -> Result<T, String> {
    let mut request = http.get(url);
    if !params.is_empty() {
        request = request.query(params);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format!("Не удалось связаться с Modrinth: {e}"))?;

    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("Modrinth ограничил частоту запросов. Подождите немного.".to_string());
    }
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        let body: String = body.chars().take(200).collect();
        return Err(format!("Modrinth вернул {status}: {body}"));
    }
    response
        .json::<T>()
        .await
        .map_err(|e| format!("Некорректный ответ Modrinth: {e}"))
}
