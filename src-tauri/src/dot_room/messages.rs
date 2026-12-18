use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::dot_accounts;
use crate::error::{AppError, AppResult};

use super::client::*;
use super::models::*;

fn parse_dot_item(item: &Value) -> Option<OfficialDotInfo> {
    let id = item.get("id").and_then(Value::as_str)?.to_string();
    let messaging_room_id = item
        .get("messaging_room_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if messaging_room_id.is_empty() {
        return None;
    }
    let raw_name = item
        .get("display_name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let char_name = item
        .pointer("/avatar_manifest/appearance/sourceCharacter/name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let display_name = if !raw_name.is_empty() {
        raw_name.to_string()
    } else if !char_name.is_empty() {
        format!("Dot · {char_name}")
    } else {
        format!("Dot ({})", &id.chars().take(8).collect::<String>())
    };
    let preview = item
        .pointer("/messaging_room_preview/text")
        .or_else(|| item.get("description"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    Some(OfficialDotInfo {
        id,
        display_name,
        messaging_room_id,
        avatar_url: item
            .get("avatar_url")
            .and_then(Value::as_str)
            .map(ToString::to_string),
        status: item
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("active")
            .to_string(),
        is_paused: item
            .get("is_paused")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        active_root_thread_id: item
            .get("active_root_thread_id")
            .and_then(Value::as_str)
            .map(ToString::to_string),
        owner_account_user_id: item
            .get("owner_account_user_id")
            .and_then(Value::as_str)
            .map(ToString::to_string),
        preview,
    })
}

pub async fn list_account_dots(account_id: &str) -> AppResult<Vec<OfficialDotInfo>> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let res = with_chatgpt_headers(client.get(format!("{CHATGPT_BACKEND}/tbo")), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("拉取 Dot 列表失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "获取账号 Dot 列表失败"));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Message(format!("解析 Dot 列表失败: {err}")))?;
    let items = val
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(items.iter().filter_map(parse_dot_item).collect())
}

fn classify_sender(item: &Value, cred: &AccountCred) -> String {
    let role = item.get("role").and_then(Value::as_str).unwrap_or("");
    if role == "assistant" {
        return "dot".into();
    }
    if role == "system" {
        return "system".into();
    }
    let author = item
        .get("account_user_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    // In ChatGPT Dot rooms, Dot's own replies arrive with role="user" and
    // account_user_id="calpico-member-<hex>"! Real human messages carry the
    // owner's user-XXXX id (or user-XXXX__accountId) or have request_id set.
    if author.starts_with("calpico-member-") {
        return "dot".into();
    }
    if !cred.user_id.is_empty() && (author == cred.user_id || author.starts_with(&cred.user_id)) {
        return "user".into();
    }
    if !cred.account_id.is_empty() && author.ends_with(&cred.account_id) {
        return "user".into();
    }
    if item.get("request_id").and_then(Value::as_str).is_some() {
        return "user".into();
    }
    "dot".into()
}

fn parse_reactions(item: &Value, cred: &AccountCred) -> Vec<DotReactionView> {
    let Some(map) = item.get("reactions").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut grouped: Vec<DotReactionView> = Vec::new();
    let mut add = |emoji: &str, count: usize, reacted: bool| {
        let clean = emoji.trim();
        if clean.is_empty() || count == 0 {
            return;
        }
        if let Some(existing) = grouped.iter_mut().find(|r| r.emoji == clean) {
            existing.count += count;
            existing.reacted |= reacted;
        } else {
            grouped.push(DotReactionView {
                emoji: clean.to_string(),
                count,
                reacted,
            });
        }
    };

    for (key, val) in map {
        match val {
            // Real official Dot schema: { "<account_user_id>": "😂" }
            Value::String(emoji) => {
                let mine = (!cred.user_id.is_empty() && key.starts_with(&cred.user_id))
                    || (!cred.account_id.is_empty() && key.ends_with(&cred.account_id));
                add(emoji, 1, mine);
            }
            Value::Array(users) => {
                let mine = users.iter().any(|u| {
                    let s = u.as_str().unwrap_or("");
                    (!cred.user_id.is_empty() && s.starts_with(&cred.user_id))
                        || (!cred.account_id.is_empty() && s.ends_with(&cred.account_id))
                });
                add(key, users.len(), mine);
            }
            Value::Number(n) => add(key, n.as_u64().unwrap_or(1) as usize, false),
            Value::Object(obj) => {
                if let Some(emoji) = obj
                    .get("reaction")
                    .or_else(|| obj.get("emoji"))
                    .and_then(Value::as_str)
                {
                    let mine = (!cred.user_id.is_empty() && key.starts_with(&cred.user_id))
                        || (!cred.account_id.is_empty() && key.ends_with(&cred.account_id));
                    add(emoji, 1, mine);
                } else {
                    let c = obj.get("count").and_then(Value::as_u64).unwrap_or(1) as usize;
                    let m = obj
                        .get("viewer_has_reacted")
                        .or_else(|| obj.get("viewerHasReacted"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    add(key, c, m);
                }
            }
            _ => {}
        }
    }
    grouped
}

pub(super) fn parse_room_messages(val: &Value, cred: &AccountCred) -> Vec<DotRoomMessageView> {
    let items = val
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for item in items {
        if item.get("deleted_at").is_some_and(|v| !v.is_null()) {
            continue;
        }
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if id.is_empty() {
            continue;
        }
        let text = item
            .pointer("/content/text")
            .and_then(Value::as_str)
            .or_else(|| item.get("preview").and_then(Value::as_str))
            .unwrap_or_default()
            .to_string();
        let attachments: Vec<DotRoomAttachmentView> = item
            .pointer("/content/attachments")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|att| {
                        let file_id = att
                            .get("file_id")
                            .or_else(|| att.pointer("/file/file_id"))
                            .or_else(|| att.pointer("/file/id"))
                            .or_else(|| att.get("id"))
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string();
                        let name = att
                            .pointer("/file/name")
                            .or_else(|| att.get("name"))
                            .or_else(|| att.get("file_name"))
                            .and_then(Value::as_str)
                            .unwrap_or("附件")
                            .to_string();
                        let mime_type = att
                            .pointer("/file/mime_type")
                            .or_else(|| att.get("mime_type"))
                            .and_then(Value::as_str)
                            .unwrap_or("application/octet-stream")
                            .to_string();
                        let size_bytes = att
                            .pointer("/file/size_bytes")
                            .or_else(|| att.get("size_bytes"))
                            .and_then(Value::as_u64);
                        let download_url = att
                            .pointer("/file/download_url")
                            .or_else(|| att.get("download_url"))
                            .and_then(Value::as_str)
                            .map(ToString::to_string);
                        if file_id.is_empty() && name == "附件" {
                            None
                        } else {
                            Some(DotRoomAttachmentView {
                                file_id,
                                name,
                                mime_type,
                                size_bytes,
                                download_url,
                            })
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        if text.trim().is_empty() && attachments.is_empty() {
            continue;
        }
        let created_at = item
            .get("created_at")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let updated_at = item
            .get("updated_at")
            .and_then(Value::as_str)
            .unwrap_or(&created_at)
            .to_string();
        let sender = classify_sender(&item, cred);
        let reply_to_id = item
            .pointer("/reply_to/message_id")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let reactions = parse_reactions(&item, cred);
        let option_picker = item
            .pointer("/message_metadata/option_picker")
            .and_then(|op| {
                let opts: Vec<String> = op
                    .get("options")
                    .and_then(Value::as_array)?
                    .iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .filter(|s| !s.trim().is_empty())
                    .collect();
                if opts.is_empty() {
                    return None;
                }
                let selected = op
                    .get("selected")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .filter(|&idx| idx < opts.len());
                Some(DotOptionPickerView {
                    options: opts,
                    selected,
                })
            });
        let is_option_picker_reply = item
            .pointer("/message_metadata/option_picker/selection")
            .and_then(Value::as_u64)
            .is_some();
        out.push(DotRoomMessageView {
            id,
            sender,
            text,
            attachments,
            reply_to_id,
            reactions,
            option_picker,
            is_option_picker_reply,
            created_at,
            updated_at,
        });
    }
    // Sort chronologically (oldest -> newest)
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    out
}

pub(super) async fn fetch_room_messages_raw(
    client: &reqwest::Client,
    cred: &AccountCred,
    room_id: &str,
    limit: usize,
) -> AppResult<Vec<DotRoomMessageView>> {
    fetch_room_messages_page(client, cred, room_id, limit, None).await
}

async fn fetch_room_messages_page(
    client: &reqwest::Client,
    cred: &AccountCred,
    room_id: &str,
    limit: usize,
    before_message_id: Option<&str>,
) -> AppResult<Vec<DotRoomMessageView>> {
    let mut url = reqwest::Url::parse(&format!(
        "{CHATGPT_BACKEND}/messaging/rooms/{room_id}/messages"
    ))
    .map_err(|err| AppError::Message(format!("构造 Dot 房间地址失败: {err}")))?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("limit", &limit.clamp(1, 32).to_string());
        if let Some(before) = before_message_id.map(str::trim).filter(|s| !s.is_empty()) {
            qp.append_pair("before", before);
        }
    }
    let res = with_chatgpt_headers(client.get(url), cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("同步 Dot 房间消息失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "同步 Dot 房间消息失败"));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Message(format!("解析 Dot 房间消息失败: {err}")))?;
    Ok(parse_room_messages(&val, cred))
}

pub async fn list_room_messages_before(
    account_id: &str,
    room_id: &str,
    before_message_id: &str,
    limit: usize,
) -> AppResult<Vec<DotRoomMessageView>> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    fetch_room_messages_page(&client, &cred, room_id, limit, Some(before_message_id)).await
}

pub async fn sync_room(
    account_id: &str,
    room_id: Option<String>,
    limit: Option<usize>,
) -> AppResult<DotRoomSyncSnapshot> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let dots = list_account_dots(account_id).await?;
    let dot = match room_id.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(rid) => dots
            .into_iter()
            .find(|d| d.messaging_room_id == rid)
            .ok_or_else(|| AppError::Message(format!("当前账号下未找到房间 {rid}")))?,
        None => dots.into_iter().next().ok_or_else(|| {
            AppError::Message("该账号尚未创建 Dot，请先在 ChatGPT 网页端初始化一次 Dot。".into())
        })?,
    };
    let messages =
        fetch_room_messages_raw(&client, &cred, &dot.messaging_room_id, limit.unwrap_or(32))
            .await?;
    Ok(DotRoomSyncSnapshot { dot, messages })
}

pub(super) fn is_allowed_chatgpt_media_url(raw: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    host == "chatgpt.com"
        || host == "chat.openai.com"
        || host.ends_with(".oaiusercontent.com")
        || host.ends_with(".oaistatic.com")
}

pub async fn fetch_room_image_data_url(
    account_id: &str,
    room_id: &str,
    file_id: &str,
    download_url: Option<&str>,
    mime_type: Option<&str>,
) -> AppResult<String> {
    let cache_key = format!("{account_id}:{file_id}");
    if let Some(cached) = image_cache()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(&cache_key)
        .cloned()
    {
        return Ok(cached);
    }

    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 30)?;

    let mut candidate_url = download_url
        .map(str::trim)
        .filter(|u| !u.is_empty() && is_allowed_chatgpt_media_url(u))
        .map(ToString::to_string);

    let mut fetched: Option<(Vec<u8>, String)> = None;
    if let Some(url) = candidate_url.as_deref() {
        if let Ok(res) = with_chatgpt_headers(client.get(url), &cred).send().await {
            if res.status().is_success() {
                let ct = res
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.split(';').next().unwrap_or("").trim().to_string())
                    .filter(|s| s.starts_with("image/"));
                if let Ok(bytes) = res.bytes().await {
                    if !bytes.is_empty() && bytes.len() <= MAX_IMAGE_PREVIEW_BYTES {
                        fetched = Some((
                            bytes.to_vec(),
                            ct.unwrap_or_else(|| mime_type.unwrap_or("image/png").to_string()),
                        ));
                    }
                }
            }
        }
    }

    // Refresh download_url from room file metadata if initial URL was missing or expired
    if fetched.is_none() && !room_id.trim().is_empty() && !file_id.trim().is_empty() {
        let meta_url = format!("{CHATGPT_BACKEND}/messaging/rooms/{room_id}/files/{file_id}");
        let meta_res = with_chatgpt_headers(client.get(meta_url), &cred)
            .send()
            .await
            .map_err(|err| AppError::Message(format!("读取 Dot 图片元数据失败: {err}")))?;
        if meta_res.status().is_success() {
            if let Ok(meta) = meta_res.json::<Value>().await {
                candidate_url = meta
                    .get("download_url")
                    .or_else(|| meta.pointer("/file/download_url"))
                    .and_then(Value::as_str)
                    .filter(|u| is_allowed_chatgpt_media_url(u))
                    .map(ToString::to_string);
            }
        }
        if let Some(fresh_url) = candidate_url.as_deref() {
            let res = with_chatgpt_headers(client.get(fresh_url), &cred)
                .send()
                .await
                .map_err(|err| AppError::Message(format!("下载 Dot 图片失败: {err}")))?;
            if !res.status().is_success() {
                return Err(AppError::Message(format!(
                    "下载 Dot 图片失败 (HTTP {})",
                    res.status().as_u16()
                )));
            }
            let ct = res
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.split(';').next().unwrap_or("").trim().to_string())
                .filter(|s| s.starts_with("image/"))
                .unwrap_or_else(|| mime_type.unwrap_or("image/png").to_string());
            let bytes = res
                .bytes()
                .await
                .map_err(|err| AppError::Message(format!("读取 Dot 图片字节失败: {err}")))?;
            if bytes.len() > MAX_IMAGE_PREVIEW_BYTES {
                return Err(AppError::Message("图片体积超过 12MB 预览上限".into()));
            }
            fetched = Some((bytes.to_vec(), ct));
        }
    }

    let (bytes, ct) = fetched.ok_or_else(|| AppError::Message("未能获取该图片内容".into()))?;
    let data_url = format!("data:{ct};base64,{}", BASE64_STD.encode(&bytes));
    {
        let mut cache = image_cache().lock().unwrap_or_else(|p| p.into_inner());
        if cache.len() >= MAX_CACHED_IMAGES {
            cache.clear();
        }
        cache.insert(cache_key, data_url.clone());
    }
    Ok(data_url)
}

pub(super) fn decode_upload_bytes(raw: &str) -> AppResult<Vec<u8>> {
    let b64 = match raw.find("base64,") {
        Some(idx) => &raw[idx + 7..],
        None => raw,
    };
    BASE64_STD
        .decode(b64.trim())
        .map_err(|err| AppError::Message(format!("附件 Base64 解码失败: {err}")))
}

fn build_multipart_file_body(
    boundary: &str,
    filename: &str,
    mime_type: &str,
    bytes: &[u8],
) -> Vec<u8> {
    let safe_name = filename.replace('"', "_").replace(['\r', '\n'], "");
    let safe_mime = if mime_type.trim().is_empty() {
        "application/octet-stream"
    } else {
        mime_type.trim()
    };
    let mut body = Vec::with_capacity(bytes.len() + 256);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{safe_name}\"\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(format!("Content-Type: {safe_mime}\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

pub(super) async fn upload_room_file(
    client: &reqwest::Client,
    cred: &AccountCred,
    room_id: &str,
    upload: &DotRoomUploadInput,
) -> AppResult<String> {
    let bytes = decode_upload_bytes(&upload.data_base64)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha_hex = format!("{:x}", hasher.finalize());
    let upload_id = Uuid::new_v4().to_string();
    let mime = if upload.mime_type.trim().is_empty() {
        "application/octet-stream"
    } else {
        upload.mime_type.trim()
    };

    // Step 1: Reserve upload slot
    let reserve_url = format!("{CHATGPT_BACKEND}/messaging/rooms/{room_id}/files/uploads");
    let reserve_res = with_chatgpt_headers(client.post(&reserve_url), cred)
        .header("content-type", "application/json")
        .json(&json!({
            "upload_id": upload_id,
            "name": upload.name,
            "mime_type": mime,
            "content_sha256": sha_hex,
        }))
        .send()
        .await
        .map_err(|err| AppError::Message(format!("预留 Dot 文件上传槽失败: {err}")))?;
    let r_status = reserve_res.status().as_u16();
    let r_text = reserve_res.text().await.unwrap_or_default();
    if !(200..300).contains(&r_status) {
        return Err(parse_error_detail(
            r_status,
            &r_text,
            "Dot 房间文件上传预留失败",
        ));
    }
    let reserved: Value = serde_json::from_str(&r_text).unwrap_or(Value::Null);
    if reserved.get("status").and_then(Value::as_str) == Some("ready") {
        if let Some(fid) = reserved.get("id").and_then(Value::as_str) {
            return Ok(fid.to_string());
        }
    }

    // Step 2: Complete upload with multipart FormData ("file")
    let boundary = format!("----CTMDotBoundary{}", Uuid::new_v4().simple());
    let mp_body = build_multipart_file_body(&boundary, &upload.name, mime, &bytes);
    let complete_url =
        format!("{CHATGPT_BACKEND}/messaging/rooms/{room_id}/files/uploads/{upload_id}/complete");
    let comp_res = with_chatgpt_headers(client.post(&complete_url), cred)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(mp_body)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("上传文件到 Dot 房间失败: {err}")))?;
    let c_status = comp_res.status().as_u16();
    let c_text = comp_res.text().await.unwrap_or_default();
    if !(200..300).contains(&c_status) {
        return Err(parse_error_detail(
            c_status,
            &c_text,
            "Dot 房间文件上传完成失败",
        ));
    }
    let completed: Value = serde_json::from_str(&c_text).unwrap_or(Value::Null);
    completed
        .get("id")
        .or_else(|| completed.get("file_id"))
        .or_else(|| reserved.get("id"))
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or_else(|| AppError::Message("Dot 文件上传成功但未返回 file_id".into()))
}

pub fn stop_room_watch(account_id: &str) {
    if let Some(flag) = poll_cancels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(account_id)
    {
        flag.store(true, Ordering::SeqCst);
    }
}

pub async fn send_room_message<F>(
    req: DotRoomSendRequest,
    mut emit: F,
) -> AppResult<Vec<DotRoomMessageView>>
where
    F: FnMut(DotRoomSyncEvent) + Send,
{
    let cred = resolve_cred(&req.account_id)?;
    let client = build_client(&cred.proxy_url, 60)?;

    // Upload any pasted images / attached files straight into official Dot room
    let mut attachments = Vec::new();
    for up in &req.uploads {
        let file_id = upload_room_file(&client, &cred, &req.room_id, up).await?;
        attachments.push(json!({ "type": "file", "file_id": file_id }));
    }

    // Capture baseline latest Dot message id + updated_at before sending
    let before_msgs = fetch_room_messages_raw(&client, &cred, &req.room_id, 32)
        .await
        .unwrap_or_default();
    let before_dot_sig: Vec<(String, String, String)> = before_msgs
        .iter()
        .filter(|m| m.sender == "dot")
        .map(|m| (m.id.clone(), m.updated_at.clone(), m.text.clone()))
        .collect();

    let request_id = Uuid::new_v4().to_string();
    let send_url = format!("{CHATGPT_BACKEND}/messaging/rooms/{}/messages", req.room_id);
    let mut body = json!({
        "content": {
            "text": req.text,
            "attachments": attachments,
        },
        "request_id": request_id,
        "idempotency_token": request_id,
        "timezone_offset_min": 0,
    });
    if let Some(reply_id) = req
        .reply_to_message_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        body["reply_to"] = json!({ "message_id": reply_id });
    }
    if let Some(selection) = req.option_picker_selection {
        body["message_metadata"] = json!({
            "option_picker": { "selection": selection }
        });
    }
    let send_res = with_chatgpt_headers(client.post(&send_url), &cred)
        .header("content-type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("发送消息到官方 Dot 房间失败: {err}")))?;
    let status = send_res.status().as_u16();
    let res_text = send_res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(
            status,
            &res_text,
            "发送消息到 Dot 房间失败",
        ));
    }

    let mut latest = fetch_room_messages_raw(&client, &cred, &req.room_id, 32)
        .await
        .unwrap_or(before_msgs);

    emit(DotRoomSyncEvent {
        account_id: req.account_id.clone(),
        room_id: req.room_id.clone(),
        kind: "sent".into(),
        messages: latest.clone(),
        waiting: req.wait_for_reply,
        error: None,
    });

    if !req.wait_for_reply {
        return Ok(latest);
    }

    // Watch official Dot room for Dot's real reply until settled
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        poll_cancels()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(req.account_id.clone(), cancel_flag.clone());
    }

    let mut last_dot_sig = before_dot_sig;
    let mut got_new_dot_reply = false;
    let mut stable_ticks: u32 = 0;
    let max_wait_ticks: u32 = 90; // ~2.5 minutes max watch

    for _ in 0..max_wait_ticks {
        if cancel_flag.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(1600)).await;
        if cancel_flag.load(Ordering::SeqCst) {
            break;
        }
        if let Ok(polled) = fetch_room_messages_raw(&client, &cred, &req.room_id, 32).await {
            let cur_dot_sig: Vec<(String, String, String)> = polled
                .iter()
                .filter(|m| m.sender == "dot")
                .map(|m| (m.id.clone(), m.updated_at.clone(), m.text.clone()))
                .collect();
            latest = polled;
            if cur_dot_sig != last_dot_sig {
                got_new_dot_reply = true;
                stable_ticks = 0;
                last_dot_sig = cur_dot_sig;
                emit(DotRoomSyncEvent {
                    account_id: req.account_id.clone(),
                    room_id: req.room_id.clone(),
                    kind: "update".into(),
                    messages: latest.clone(),
                    waiting: true,
                    error: None,
                });
            } else if got_new_dot_reply {
                stable_ticks += 1;
                // Wait ~6.4 seconds after Dot stops posting additional bubbles
                if stable_ticks >= 4 {
                    break;
                }
            }
        }
    }

    {
        let mut map = poll_cancels().lock().unwrap_or_else(|p| p.into_inner());
        if map
            .get(&req.account_id)
            .is_some_and(|existing| Arc::ptr_eq(existing, &cancel_flag))
        {
            map.remove(&req.account_id);
        }
    }

    emit(DotRoomSyncEvent {
        account_id: req.account_id,
        room_id: req.room_id,
        kind: "done".into(),
        messages: latest.clone(),
        waiting: false,
        error: None,
    });
    Ok(latest)
}

pub async fn react_room_message(
    account_id: &str,
    room_id: &str,
    message_id: &str,
    reaction: Option<&str>,
) -> AppResult<()> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let url =
        format!("{CHATGPT_BACKEND}/messaging/rooms/{room_id}/messages/{message_id}/reactions");
    let res = match reaction.map(str::trim).filter(|s| !s.is_empty()) {
        Some(emoji) => with_chatgpt_headers(client.post(&url), &cred)
            .header("content-type", "application/json")
            .json(&json!({ "reaction": emoji }))
            .send()
            .await
            .map_err(|err| AppError::Message(format!("发送表情回应失败: {err}")))?,
        None => with_chatgpt_headers(client.delete(&url), &cred)
            .send()
            .await
            .map_err(|err| AppError::Message(format!("取消表情回应失败: {err}")))?,
    };
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        let text = res.text().await.unwrap_or_default();
        return Err(parse_error_detail(status, &text, "更新消息表情回应失败"));
    }
    Ok(())
}

pub async fn peek_all_accounts_latest() -> AppResult<Vec<DotRoomLatestPeek>> {
    let accounts = dot_accounts::list_accounts()?;
    let mut handles = Vec::new();
    for acc in accounts {
        let has_at = dot_accounts::load_imported_auth(&acc.id)
            .and_then(|a| a.access_token)
            .is_some_and(|t| !t.trim().is_empty());
        if !has_at {
            continue;
        }
        handles.push(tokio::spawn(async move {
            let dots = list_account_dots(&acc.id).await.ok()?;
            let dot = dots.into_iter().next()?;
            let cred = resolve_cred(&acc.id).ok()?;
            let client = build_client(&cred.proxy_url, 18).ok()?;
            let msgs = fetch_room_messages_page(&client, &cred, &dot.messaging_room_id, 1, None)
                .await
                .ok()?;
            let last = msgs.into_iter().last()?;
            let preview = if !last.text.trim().is_empty() {
                last.text.chars().take(90).collect::<String>()
            } else if let Some(att) = last.attachments.first() {
                format!("[附件] {}", att.name)
            } else {
                "新消息".into()
            };
            Some(DotRoomLatestPeek {
                account_id: acc.id,
                account_name: acc.name,
                dot_name: dot.display_name,
                room_id: dot.messaging_room_id,
                latest_message_id: last.id,
                latest_sender: last.sender,
                latest_preview: preview,
                latest_created_at: last.created_at,
            })
        }));
    }
    let mut out = Vec::new();
    for h in handles {
        if let Ok(Some(item)) = h.await {
            out.push(item);
        }
    }
    Ok(out)
}

pub async fn transcribe_audio(
    account_id: &str,
    audio_base64: &str,
    mime_type: Option<&str>,
) -> AppResult<String> {
    let audio_bytes = decode_upload_bytes(audio_base64)?;
    if audio_bytes.is_empty() {
        return Err(AppError::Message("录音数据为空，请重试".into()));
    }
    if audio_bytes.len() > 15 * 1024 * 1024 {
        return Err(AppError::Message("单次录音体积超过 15 MB 上限".into()));
    }
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 60)?;

    let ct = mime_type
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("audio/wav");
    let filename = if ct.contains("webm") {
        "dictation.webm"
    } else if ct.contains("ogg") {
        "dictation.ogg"
    } else if ct.contains("mp4") || ct.contains("m4a") {
        "dictation.m4a"
    } else {
        "dictation.wav"
    };
    let boundary = format!("----DotDictation{}", Uuid::new_v4().simple());
    let mut body = Vec::with_capacity(audio_bytes.len() + 256);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {ct}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(&audio_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let res = with_chatgpt_headers(client.post(format!("{CHATGPT_BACKEND}/transcribe")), &cred)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("调用官方语音转写失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "官方语音转写失败"));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Message(format!("解析语音转写结果失败: {err}")))?;
    Ok(val
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string())
}
