//! Клиент CurseForge Core API для каталога модов.

use serde::Deserialize;
use std::path::Path;

use crate::modrinth::{InstalledMod, SearchHit, VersionSummary};
use crate::store::{mods_dir, Instance};

const BASE_URL: &str = "https://api.curseforge.com/v1";
const GAME_ID: u32 = 432;
const CLASS_MOD: u32 = 6;

#[derive(Debug, Deserialize)]
struct CfLogo {
    #[serde(rename = "thumbnailUrl", default)]
    thumbnail_url: Option<String>,
    #[serde(rename = "url", default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CfAuthor {
    name: String,
}

#[derive(Debug, Deserialize)]
struct CfMod {
    id: u32,
    name: String,
    slug: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(rename = "downloadCount", default)]
    download_count: u64,
    #[serde(default)]
    logo: Option<CfLogo>,
    #[serde(default)]
    authors: Vec<CfAuthor>,
}

#[derive(Debug, Deserialize)]
struct CfSearchResponse {
    data: Vec<CfMod>,
}

#[derive(Debug, Deserialize, Clone)]
struct CfHash {
    value: String,
    algo: u8,
}

#[derive(Debug, Deserialize, Clone)]
struct CfFile {
    id: u32,
    #[serde(rename = "modId")]
    mod_id: u32,
    #[serde(rename = "fileName")]
    file_name: String,
    #[serde(rename = "downloadUrl", default)]
    download_url: Option<String>,
    #[serde(rename = "fileLength", default)]
    file_length: u64,
    #[serde(default)]
    hashes: Vec<CfHash>,
}

#[derive(Debug, Deserialize)]
struct CfFilesResponse {
    data: Vec<CfFile>,
}

#[derive(Debug, Deserialize)]
struct CfModDetail {
    data: CfMod,
}

fn loader_code(loader: &str) -> Result<u8, String> {
    match loader {
        "fabric" => Ok(4),
        "forge" => Ok(1),
        "neoforge" => Ok(6),
        "quilt" => Ok(5),
        _ => Err("CurseForge не поддерживает этот загрузчик.".to_string()),
    }
}

pub async fn search(
    http: &reqwest::Client,
    mc_version: &str,
    loader: &str,
    query: &str,
    offset: u32,
    limit: u32,
    api_key: &str,
    class_id: u32,
) -> Result<Vec<SearchHit>, String> {
    // Моды и сборки требуют модовый загрузчик; ресурс-/дата-паки — нет.
    let needs_modded = matches!(class_id, 6 | 4471);
    if needs_modded && !crate::modrinth::mods_allowed_loader(loader) {
        return Err(
            "Для модов и сборок нужна сборка с Fabric, Quilt, Forge или NeoForge."
                .to_string(),
        );
    }
    let loader_code = if needs_modded {
        Some(loader_code(loader)?)
    } else {
        None
    };
    let mut request = http.get(format!("{BASE_URL}/mods/search"));
    request = request
        .query(&[("gameId", GAME_ID.to_string())])
        .query(&[("classId", class_id.to_string())])
        .query(&[("pageSize", limit.to_string())])
        .query(&[("index", offset.to_string())])
        .query(&[("searchFilter", query.to_string())])
        .query(&[("sortField", "2".to_string())])
        .query(&[("sortOrder", "desc".to_string())]);
    if !mc_version.is_empty() {
        request = request.query(&[("gameVersion", mc_version.to_string())]);
    }
    if let Some(loader) = loader_code {
        request = request.query(&[("modLoaderType", loader.to_string())]);
    }
    let response = request
        .header("x-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Не удалось связаться с CurseForge: {e}"))?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let body: String = body.chars().take(200).collect();
        return Err(format!("CurseForge вернул {status}: {body}"));
    }
    let parsed: CfSearchResponse = response
        .json()
        .await
        .map_err(|e| format!("Некорректный ответ CurseForge: {e}"))?;

    Ok(parsed
        .data
        .into_iter()
        .map(|mod_item| SearchHit {
            project_id: mod_item.id.to_string(),
            slug: mod_item.slug,
            title: mod_item.name,
            description: mod_item.summary.unwrap_or_default(),
            icon_url: mod_item
                .logo
                .and_then(|logo| logo.thumbnail_url.or(logo.url)),
            downloads: mod_item.download_count,
            follows: 0,
            author: mod_item
                .authors
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            categories: Vec::new(),
        })
        .collect())
}

pub async fn install_mod(
    http: &reqwest::Client,
    inst: &Instance,
    mod_id: u32,
    api_key: &str,
) -> Result<InstalledMod, String> {
    if !crate::modrinth::mods_allowed(inst) {
        return Err(
            "Vanilla не поддерживает моды. Создайте сборку с Fabric, Quilt, Forge или NeoForge."
                .to_string(),
        );
    }
    let loader = loader_code(&inst.loader)?;

    // Метаданные мода нужны для названия и иконки в списке.
    let detail: CfModDetail = http
        .get(format!("{BASE_URL}/mods/{mod_id}"))
        .header("x-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Не удалось получить мод CurseForge: {e}"))?
        .error_for_status()
        .map_err(|e| format!("CurseForge вернул ошибку: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Некорректный ответ CurseForge: {e}"))?;

    let mut request = http.get(format!("{BASE_URL}/mods/{mod_id}/files"));
    if !inst.mc_version.is_empty() {
        request = request.query(&[("gameVersion", inst.mc_version.clone())]);
    }
    request = request.query(&[("modLoaderType", loader.to_string())]);
    let files: Vec<CfFile> = request
        .header("x-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Не удалось получить файлы мода: {e}"))?
        .error_for_status()
        .map_err(|e| format!("CurseForge вернул ошибку: {e}"))?
        .json::<CfFilesResponse>()
        .await
        .map_err(|e| format!("Некорректный ответ CurseForge: {e}"))?
        .data;

    let file = files
        .into_iter()
        .max_by_key(|item| item.id)
        .ok_or_else(|| "Нет версии мода, совместимой с этой сборкой и загрузчиком.".to_string())?;

    let url = file
        .download_url
        .clone()
        .ok_or_else(|| "CurseForge запретил прямую загрузку этого файла.".to_string())?;
    let filename = safe_filename(&file.file_name)?;
    let dest = mods_dir(&inst.id).join(&filename);
    let sha1 = download_file(http, &url, &dest, &file.hashes).await?;

    let record = InstalledMod {
        project_id: mod_id.to_string(),
        slug: detail.data.slug,
        title: detail.data.name,
        icon_url: detail
            .data
            .logo
            .and_then(|logo| logo.thumbnail_url.or(logo.url)),
        version_id: file.id.to_string(),
        version_number: file.file_name.clone(),
        filename,
        sha1,
        installed_at: crate::store::now_secs(),
        size_bytes: file.file_length,
        source: "curseforge".to_string(),
    };
    crate::modrinth::upsert_mods(inst, vec![record.clone()]).await?;
    Ok(record)
}

/// Файлы мода: только под версию игры и загрузчик сборки.
async fn fetch_files(
    http: &reqwest::Client,
    inst: &Instance,
    mod_id: u32,
    api_key: &str,
) -> Result<Vec<CfFile>, String> {
    let loader = loader_code(&inst.loader)?;
    let mut request = http.get(format!("{BASE_URL}/mods/{mod_id}/files"));
    if !inst.mc_version.is_empty() {
        request = request.query(&[("gameVersion", inst.mc_version.clone())]);
    }
    request = request.query(&[("modLoaderType", loader.to_string())]);
    let response: CfFilesResponse = request
        .header("x-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Не удалось получить файлы мода: {e}"))?
        .error_for_status()
        .map_err(|e| format!("CurseForge вернул ошибку: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Некорректный ответ CurseForge: {e}"))?;
    Ok(response.data)
}

/// Есть ли файл новее установленного. Возвращает id и имя файла.
pub async fn check_update(
    http: &reqwest::Client,
    inst: &Instance,
    installed: &InstalledMod,
    api_key: &str,
) -> Result<Option<(String, String)>, String> {
    let mod_id: u32 = installed
        .project_id
        .parse()
        .map_err(|_| "Некорректный ID мода CurseForge.".to_string())?;
    let current: Option<u32> = installed.version_id.parse().ok();
    let files = fetch_files(http, inst, mod_id, api_key).await?;
    let latest = files
        .into_iter()
        .filter(|file| file.download_url.is_some())
        .max_by_key(|file| file.id);
    Ok(match latest {
        Some(file) if current.map(|current| file.id > current).unwrap_or(true) => {
            Some((file.id.to_string(), file.file_name))
        }
        _ => None,
    })
}

/// Ставит конкретный файл мода CurseForge — так приходит обновление.
pub async fn install_file(
    http: &reqwest::Client,
    inst: &Instance,
    mod_id: u32,
    file_id: u32,
    api_key: &str,
) -> Result<InstalledMod, String> {
    if !crate::modrinth::mods_allowed(inst) {
        return Err(
            "Vanilla не поддерживает моды. Создайте сборку с Fabric, Quilt, Forge или NeoForge."
                .to_string(),
        );
    }
    let detail: CfModDetail = http
        .get(format!("{BASE_URL}/mods/{mod_id}"))
        .header("x-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Не удалось получить мод CurseForge: {e}"))?
        .error_for_status()
        .map_err(|e| format!("CurseForge вернул ошибку: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Некорректный ответ CurseForge: {e}"))?;

    let files = fetch_files(http, inst, mod_id, api_key).await?;
    let file = files
        .into_iter()
        .find(|item| item.id == file_id)
        .ok_or_else(|| "Файл этой версии не подходит сборке.".to_string())?;

    let url = file
        .download_url
        .clone()
        .ok_or_else(|| "CurseForge запретил прямую загрузку этого файла.".to_string())?;
    let filename = safe_filename(&file.file_name)?;
    let dest = mods_dir(&inst.id).join(&filename);
    let sha1 = download_file(http, &url, &dest, &file.hashes).await?;

    let record = InstalledMod {
        project_id: mod_id.to_string(),
        slug: detail.data.slug,
        title: detail.data.name,
        icon_url: detail
            .data
            .logo
            .and_then(|logo| logo.thumbnail_url.or(logo.url)),
        version_id: file.id.to_string(),
        version_number: file.file_name.clone(),
        filename,
        sha1,
        installed_at: crate::store::now_secs(),
        size_bytes: file.file_length,
        source: "curseforge".to_string(),
    };
    crate::modrinth::upsert_mods(inst, vec![record.clone()]).await?;
    Ok(record)
}

async fn download_file(
    http: &reqwest::Client,
    url: &str,
    dest: &Path,
    hashes: &[CfHash],
) -> Result<String, String> {
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Не удалось скачать файл мода: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "CurseForge CDN вернул {} при скачивании мода.",
            response.status()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Не удалось прочитать файл мода: {e}"))?;

    let actual = sha1_hex(&bytes);
    if let Some(expected) = hashes.iter().find(|h| h.algo == 1).map(|h| h.value.as_str()) {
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

fn sha1_hex(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    use std::fmt::Write;
    let digest = Sha1::digest(bytes);
    let mut out = String::with_capacity(40);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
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

/// Список версий CurseForge-контента, совместимых со сборкой.
pub async fn list_versions(
    http: &reqwest::Client,
    inst: &Instance,
    mod_id: u32,
    api_key: &str,
    content_type: &str,
) -> Result<Vec<VersionSummary>, String> {
    let needs_modded = matches!(content_type, "mod" | "modpack");
    if needs_modded && !crate::modrinth::mods_allowed(inst) {
        return Err(
            "Для модов и сборок нужна сборка с Fabric, Quilt, Forge или NeoForge."
                .to_string(),
        );
    }
    // Фильтр по загрузчику только для модов: файлы сборок/текстурпаков/дата-паков
    // не привязаны к одному загрузчику, иначе список версий пуст.
    let loader = if content_type == "mod" {
        Some(loader_code(&inst.loader)?)
    } else {
        None
    };

    let mut request = http.get(format!("{BASE_URL}/mods/{mod_id}/files"));
    if !inst.mc_version.is_empty() {
        request = request.query(&[("gameVersion", inst.mc_version.clone())]);
    }
    if let Some(loader) = loader {
        request = request.query(&[("modLoaderType", loader.to_string())]);
    }
    let files: Vec<CfFile> = request
        .header("x-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Не удалось получить файлы: {e}"))?
        .error_for_status()
        .map_err(|e| format!("CurseForge вернул ошибку: {e}"))?
        .json::<CfFilesResponse>()
        .await
        .map_err(|e| format!("Некорректный ответ CurseForge: {e}"))?
        .data;

    Ok(files
        .into_iter()
        .map(|file| VersionSummary {
            id: file.id.to_string(),
            name: file.file_name.clone(),
            version_number: file.file_name.clone(),
            date_published: String::new(),
            filename: file.file_name,
            size: file.file_length,
        })
        .collect())
}

/// Устанавливает контент CurseForge нужного типа (mod, modpack, resourcepack, datapack).
pub async fn install_content(
    http: &reqwest::Client,
    inst: &Instance,
    mod_id: u32,
    api_key: &str,
    content_type: &str,
    version_id: Option<u32>,
) -> Result<(), String> {
    if content_type == "mod" {
        let _ = install_mod(http, inst, mod_id, api_key).await?;
        return Ok(());
    }

    let (dest_dir, needs_loader) = match content_type {
        "modpack" => (crate::store::modpacks_dir(&inst.id), false),
        "resourcepack" => (crate::store::resourcepacks_dir(&inst.id), false),
        "datapack" => (crate::store::datapacks_dir(&inst.id), false),
        _ => return Err("Неизвестный тип контента.".to_string()),
    };

    let loader = if needs_loader {
        Some(loader_code(&inst.loader)?)
    } else {
        None
    };

    let mut request = http.get(format!("{BASE_URL}/mods/{mod_id}/files"));
    if !inst.mc_version.is_empty() {
        request = request.query(&[("gameVersion", inst.mc_version.clone())]);
    }
    if let Some(loader) = loader {
        request = request.query(&[("modLoaderType", loader.to_string())]);
    }
    let files: Vec<CfFile> = request
        .header("x-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Не удалось получить файлы: {e}"))?
        .error_for_status()
        .map_err(|e| format!("CurseForge вернул ошибку: {e}"))?
        .json::<CfFilesResponse>()
        .await
        .map_err(|e| format!("Некорректный ответ CurseForge: {e}"))?
        .data;

    let file = if let Some(vid) = version_id {
        files.into_iter().find(|f| f.id == vid)
    } else {
        files.into_iter().max_by_key(|item| item.id)
    }
    .ok_or_else(|| "Нет файла, совместимого с этой сборкой.".to_string())?;

    let url = file
        .download_url
        .clone()
        .ok_or_else(|| "CurseForge запретил прямую загрузку этого файла.".to_string())?;
    let filename = safe_filename(&file.file_name)?;
    tokio::fs::create_dir_all(&dest_dir)
        .await
        .map_err(|e| format!("Не удалось создать папку: {e}"))?;
    let dest = dest_dir.join(&filename);
    let _ = download_file(http, &url, &dest, &file.hashes).await?;
    Ok(())
}
