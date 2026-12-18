use serde_json::Value;

use crate::error::{AppError, AppResult};

use super::client::*;
use super::messages::is_allowed_chatgpt_media_url;
use super::models::*;

pub async fn list_library_files(
    account_id: &str,
    limit: usize,
) -> AppResult<Vec<DotLibraryFileView>> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let url = format!(
        "{CHATGPT_BACKEND}/files/library/nodes?limit={}",
        limit.clamp(1, 100)
    );
    let res = with_chatgpt_headers(client.get(url), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("拉取官方文件列表失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "拉取官方文件列表失败"));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Message(format!("解析官方文件列表失败: {err}")))?;
    let items = val
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for item in items {
        if item.get("kind").and_then(Value::as_str) != Some("file") {
            continue;
        }
        if item.get("trashed_at").is_some_and(|v| !v.is_null()) {
            continue;
        }
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let mime_type = item
            .get("mime_type")
            .and_then(Value::as_str)
            .unwrap_or("application/octet-stream")
            .to_string();
        let category = item
            .get("library_file_category")
            .and_then(Value::as_str)
            .unwrap_or("file")
            .to_string();
        let size_bytes = item.get("file_size_bytes").and_then(Value::as_u64);
        let updated_at = item
            .get("updated_at")
            .or_else(|| item.get("record_creation_time"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        out.push(DotLibraryFileView {
            id,
            name,
            mime_type,
            category,
            size_bytes,
            updated_at,
        });
    }
    Ok(out)
}

pub async fn fetch_library_file_bytes(
    account_id: &str,
    library_file_id: &str,
) -> AppResult<Vec<u8>> {
    let fid = library_file_id.trim();
    if fid.is_empty() {
        return Err(AppError::Message("缺少文件 ID".into()));
    }
    let cache_key = format!("{account_id}::{fid}");
    if let Some(hit) = library_file_cache()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(&cache_key)
        .cloned()
    {
        return Ok(hit);
    }

    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 120)?;
    let url = format!("{CHATGPT_BACKEND}/files/library/files/{fid}/download_url");
    let res = with_chatgpt_headers(client.get(url), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("获取文件预览链接失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "获取文件预览链接失败"));
    }
    let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let download_url = val
        .get("download_url")
        .and_then(Value::as_str)
        .filter(|u| is_allowed_chatgpt_media_url(u))
        .ok_or_else(|| AppError::Message("官方未返回有效的文件预览链接".into()))?;

    let file_res = with_chatgpt_headers(client.get(download_url), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("加载文件内容失败: {err}")))?;
    if !file_res.status().is_success() {
        return Err(AppError::Message(format!(
            "加载文件内容失败 (HTTP {})",
            file_res.status().as_u16()
        )));
    }
    let bytes = file_res
        .bytes()
        .await
        .map_err(|err| AppError::Message(format!("读取文件内容失败: {err}")))?;
    if bytes.len() > MAX_LIBRARY_FILE_PREVIEW_BYTES {
        return Err(AppError::Message(format!(
            "文件过大（{:.1} MB，预览上限 35 MB），请直接点击下载到本地查看",
            bytes.len() as f64 / (1024.0 * 1024.0)
        )));
    }
    let vec = bytes.to_vec();
    let mut cache = library_file_cache()
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if cache.len() >= MAX_CACHED_LIBRARY_FILES {
        cache.clear();
    }
    cache.insert(cache_key, vec.clone());
    Ok(vec)
}

pub async fn download_library_file(
    account_id: &str,
    library_file_id: &str,
    file_name: &str,
) -> AppResult<String> {
    let fid = library_file_id.trim();
    let bytes = fetch_library_file_bytes(account_id, fid).await?;

    let downloads = dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| AppError::Message("无法定位本机下载目录".into()))?;
    let safe_name: String = file_name
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();
    let final_name = if safe_name.is_empty() {
        format!("{fid}.bin")
    } else {
        safe_name
    };
    let dest = downloads.join(final_name);
    std::fs::write(&dest, &bytes)
        .map_err(|err| AppError::Message(format!("保存文件失败: {err}")))?;
    Ok(dest.to_string_lossy().to_string())
}

/// Saves either a Dot library file or plain text/Markdown artifact directly into a local workspace.
pub async fn save_artifact_to_workspace(
    workspace_path: &str,
    relative_path: &str,
    account_id: Option<&str>,
    library_file_id: Option<&str>,
    text_content: Option<&str>,
) -> AppResult<String> {
    let root = std::path::PathBuf::from(workspace_path.trim());
    if !root.is_dir() {
        return Err(AppError::Message(format!(
            "目标工作区目录不存在: {}",
            workspace_path.trim()
        )));
    }
    let rel_raw = relative_path.trim().replace('\\', "/");
    if rel_raw.is_empty() || rel_raw.starts_with('/') || rel_raw.contains(':') {
        return Err(AppError::Message(
            "请输入工作区内的相对路径（如 notes/essay.md）".into(),
        ));
    }
    let rel = std::path::PathBuf::from(&rel_raw);
    for comp in rel.components() {
        if matches!(
            comp,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        ) {
            return Err(AppError::Message("保存路径不能越出所选工作区目录".into()));
        }
    }
    let dest = root.join(&rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| AppError::Message(format!("创建目标子目录失败: {err}")))?;
    }
    let bytes = if let (Some(acc_id), Some(fid)) = (
        account_id.map(str::trim).filter(|s| !s.is_empty()),
        library_file_id.map(str::trim).filter(|s| !s.is_empty()),
    ) {
        fetch_library_file_bytes(acc_id, fid).await?
    } else if let Some(text) = text_content {
        text.as_bytes().to_vec()
    } else {
        return Err(AppError::Message("缺少待保存的文件或文本内容".into()));
    };
    std::fs::write(&dest, &bytes)
        .map_err(|err| AppError::Message(format!("写入工作区文件失败: {err}")))?;
    Ok(dest.to_string_lossy().to_string())
}
