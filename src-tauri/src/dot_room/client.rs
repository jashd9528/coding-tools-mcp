use std::collections::HashMap;
use std::sync::{atomic::AtomicBool, Arc, Mutex, OnceLock};
use std::time::Duration;

use base64::{
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
    Engine as _,
};
use serde_json::Value;

use crate::dot_accounts;
use crate::error::{AppError, AppResult};

pub(super) const CHATGPT_BACKEND: &str = "https://chatgpt.com/backend-api";
pub(super) const CODEX_USER_AGENT: &str = "Codex Desktop/26.1201.41126 (Windows; x86_64)";
pub(super) const MAX_IMAGE_PREVIEW_BYTES: usize = 12 * 1024 * 1024;
pub(super) const MAX_CACHED_IMAGES: usize = 64;
pub(super) const MAX_LIBRARY_FILE_PREVIEW_BYTES: usize = 35 * 1024 * 1024;
pub(super) const MAX_CACHED_LIBRARY_FILES: usize = 12;

static ROOM_POLL_CANCELS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
static IMAGE_PREVIEW_CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static LIBRARY_FILE_CACHE: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();

pub(super) fn poll_cancels() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    ROOM_POLL_CANCELS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn image_cache() -> &'static Mutex<HashMap<String, String>> {
    IMAGE_PREVIEW_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn library_file_cache() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    LIBRARY_FILE_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone)]
pub(super) struct AccountCred {
    pub(super) access_token: String,
    pub(super) account_id: String,
    pub(super) user_id: String,
    pub(super) proxy_url: String,
}

pub(super) fn decode_jwt_claims(token: &str) -> Option<Value> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .or_else(|_| URL_SAFE.decode(parts[1]))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(super) fn resolve_cred(account_id: &str) -> AppResult<AccountCred> {
    let account = dot_accounts::get_account(account_id)?;
    let auth = dot_accounts::load_imported_auth(account_id).ok_or_else(|| {
        AppError::Message(
            "该账号尚未导入 Access Token (AT)。请点击「导入 AT」或「导入本机 Codex 登录」。".into(),
        )
    })?;
    let at = auth
        .access_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::Message(
                "当前账号缺少 Access Token (AT)，无法同步官方 Dot 房间。请导入 AT / session JSON / auth.json。"
                    .into(),
            )
        })?
        .to_string();
    let claims = decode_jwt_claims(&at);
    let auth_ns = claims
        .as_ref()
        .and_then(|c| c.get("https://api.openai.com/auth"));
    let chatgpt_account_id = auth
        .session_payload
        .as_ref()
        .and_then(|v| v.pointer("/account/id").and_then(Value::as_str))
        .map(ToString::to_string)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            auth_ns
                .and_then(|a| a.get("chatgpt_account_id").and_then(Value::as_str))
                .map(ToString::to_string)
        })
        .unwrap_or_default();
    let user_id = auth
        .session_payload
        .as_ref()
        .and_then(|v| v.pointer("/user/id").and_then(Value::as_str))
        .map(ToString::to_string)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            auth_ns
                .and_then(|a| a.get("chatgpt_user_id").and_then(Value::as_str))
                .map(ToString::to_string)
        })
        .unwrap_or_default();
    Ok(AccountCred {
        access_token: at,
        account_id: chatgpt_account_id,
        user_id,
        proxy_url: account.proxy_url,
    })
}

pub(super) fn build_client(proxy_url: &str, timeout_secs: u64) -> AppResult<reqwest::Client> {
    let mut b = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(timeout_secs));
    if !proxy_url.trim().is_empty() {
        let proxy = reqwest::Proxy::all(proxy_url.trim())
            .map_err(|err| AppError::Message(format!("代理配置无效: {err}")))?;
        b = b.proxy(proxy);
    }
    b.build()
        .map_err(|err| AppError::Message(format!("初始化 HTTP 客户端失败: {err}")))
}

pub(super) fn with_chatgpt_headers(
    req: reqwest::RequestBuilder,
    cred: &AccountCred,
) -> reqwest::RequestBuilder {
    let mut r = req
        .header("authorization", format!("Bearer {}", cred.access_token))
        .header("accept", "application/json")
        .header("user-agent", CODEX_USER_AGENT);
    if !cred.account_id.is_empty() {
        r = r.header("chatgpt-account-id", &cred.account_id);
    }
    r
}

pub(super) fn parse_error_detail(status: u16, body: &str, prefix: &str) -> AppError {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.get("detail")
                .or_else(|| v.get("message"))
                .or_else(|| v.pointer("/error/message"))
                .and_then(|d| {
                    d.as_str()
                        .map(ToString::to_string)
                        .or_else(|| Some(d.to_string()))
                })
        })
        .unwrap_or_else(|| body.chars().take(260).collect());
    AppError::Message(format!("{prefix} (HTTP {status}): {detail}"))
}

pub async fn refresh_account_at(account_id: &str) -> AppResult<Option<u64>> {
    let account = dot_accounts::get_account(account_id)?;
    let existing = dot_accounts::load_imported_auth(account_id);
    let cookies = existing
        .as_ref()
        .map(|a| a.cookies.clone())
        .unwrap_or_default();
    if !cookies.is_empty() {
        let client = build_client(&account.proxy_url, 25)?;
        let cookie_header = cookies
            .iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ");
        let res = client
            .get("https://chatgpt.com/api/auth/session")
            .header("cookie", cookie_header)
            .header("accept", "application/json")
            .header(
                "user-agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36",
            )
            .send()
            .await
            .map_err(|err| AppError::Message(format!("通过 Session Cookie 刷新 AT 失败: {err}")))?;
        let status = res.status().as_u16();
        let text = res.text().await.unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(parse_error_detail(
                status,
                &text,
                "Session Cookie 已失效，请重新粘贴新的 Session 或 AT",
            ));
        }
        let payload: Value = serde_json::from_str(&text)
            .map_err(|err| AppError::Message(format!("解析 /api/auth/session 失败: {err}")))?;
        let new_at = payload
            .get("accessToken")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::Message(
                    "Session Cookie 未返回新的 accessToken，请重新登录获取凭据".into(),
                )
            })?
            .to_string();
        let mut updated = existing.unwrap_or_default();
        updated.access_token = Some(new_at);
        updated.session_payload = Some(payload);
        updated.updated_at = crate::util::time::unix_now_secs();
        let exp = updated.expires_at_unix();
        dot_accounts::save_imported_auth(account_id, &updated)?;
        return Ok(exp);
    }

    // Fallback: re-import local ~/.codex/auth.json if present
    if let Ok(imported) = dot_accounts::import_local_codex_auth_to_account(account_id) {
        return Ok(imported.expires_at_unix());
    }
    Err(AppError::Message(
        "该账号未保存 Session Cookie 且本机无 Codex 登录凭据，请点击「更换 AT」手动导入新 AT"
            .into(),
    ))
}
