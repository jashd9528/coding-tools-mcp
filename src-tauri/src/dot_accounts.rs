use std::fs;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::platform::platform;
use crate::util::fs::atomic_write_json;
use crate::util::time::unix_now_secs;

pub const DEFAULT_DOT_URL: &str = "https://chatgpt.com/dots";
pub const CHATGPT_PERSONALIZATION_URL: &str = "https://chatgpt.com/#settings/Personalization";
pub const CHATGPT_HOME_URL: &str = "https://chatgpt.com/";
pub const MAX_DOT_ACCOUNTS: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DotAccount {
    pub id: String,
    pub name: String,
    pub dot_url: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub proxy_url: String,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub last_opened_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotAccountInput {
    pub name: String,
    #[serde(default)]
    pub dot_url: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub proxy_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotAccountView {
    pub id: String,
    pub name: String,
    pub dot_url: String,
    pub notes: String,
    pub proxy_url: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub last_opened_at: Option<u64>,
    pub profile_dir: String,
    /// Runtime state: "active" | "background" | "popout" | "hibernated"
    pub status: String,
    pub current_url: Option<String>,
    /// Imported auth summary: null | "session" | "access_token" | "session+at"
    pub auth_kind: Option<String>,
    /// Unix timestamp (seconds) when the imported Access Token JWT expires, if known.
    pub auth_expires_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportedCookie {
    pub name: String,
    pub value: String,
    #[serde(default = "default_cookie_domain")]
    pub domain: String,
    #[serde(default = "default_cookie_path")]
    pub path: String,
    #[serde(default = "default_true")]
    pub secure: bool,
    #[serde(default)]
    pub http_only: bool,
}

fn default_cookie_domain() -> String {
    "chatgpt.com".to_string()
}
fn default_cookie_path() -> String {
    "/".to_string()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedDotAuth {
    #[serde(default)]
    pub cookies: Vec<ImportedCookie>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub session_payload: Option<Value>,
    pub updated_at: u64,
}

impl ImportedDotAuth {
    pub fn kind(&self) -> Option<String> {
        let has_cookie = !self.cookies.is_empty();
        let has_at = self.access_token.as_deref().is_some_and(|s| !s.is_empty());
        match (has_cookie, has_at) {
            (true, true) => Some("session+at".into()),
            (true, false) => Some("session".into()),
            (false, true) => Some("access_token".into()),
            (false, false) => None,
        }
    }

    pub fn expires_at_unix(&self) -> Option<u64> {
        if let Some(at) = self.access_token.as_deref().map(str::trim) {
            if let Some(exp) = decode_jwt_exp(at) {
                return Some(exp);
            }
        }
        None
    }
}

pub fn decode_jwt_exp(token: &str) -> Option<u64> {
    let mut parts = token.split('.');
    let _header = parts.next()?;
    let payload = parts.next()?;
    let _sig = parts.next()?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| URL_SAFE.decode(payload))
        .ok()?;
    let val: Value = serde_json::from_slice(&bytes).ok()?;
    val.get("exp").and_then(Value::as_u64)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDotAuthResult {
    pub account: DotAccountView,
    pub auth_kind: String,
    pub cookie_count: usize,
    pub has_access_token: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotPromptPreset {
    pub id: String,
    pub title: String,
    pub badge: String,
    pub summary: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DotAccountsFile {
    version: u32,
    accounts: Vec<DotAccount>,
}

pub fn accounts_file_path() -> AppResult<PathBuf> {
    Ok(platform()
        .app_config_dir()?
        .join("data")
        .join("dot_accounts.json"))
}

pub fn profiles_root_dir() -> AppResult<PathBuf> {
    Ok(platform().app_config_dir()?.join("dot-profiles"))
}

pub fn validate_account_id(id: &str) -> AppResult<()> {
    let valid = (4..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !valid {
        return Err(AppError::Message("无效的 Dot 账号 ID".into()));
    }
    Ok(())
}

pub fn profile_dir_for(id: &str) -> AppResult<PathBuf> {
    validate_account_id(id)?;
    Ok(profiles_root_dir()?.join(id))
}

pub fn imported_auth_path_for(id: &str) -> AppResult<PathBuf> {
    Ok(profile_dir_for(id)?.join("imported-auth.json"))
}

pub fn load_imported_auth(id: &str) -> Option<ImportedDotAuth> {
    let path = imported_auth_path_for(id).ok()?;
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn save_imported_auth(id: &str, auth: &ImportedDotAuth) -> AppResult<()> {
    let path = imported_auth_path_for(id)?;
    atomic_write_json(&path, auth)
}

pub fn clear_imported_auth(id: &str) -> AppResult<()> {
    let path = imported_auth_path_for(id)?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

pub fn import_local_codex_auth_to_account(account_id: &str) -> AppResult<ImportedDotAuth> {
    get_account(account_id)?;
    let home = dirs::home_dir()
        .ok_or_else(|| AppError::Message("无法定位用户主目录以读取 ~/.codex/auth.json".into()))?;
    let auth_path = home.join(".codex").join("auth.json");
    if !auth_path.exists() {
        return Err(AppError::Message(format!(
            "未找到本机 Codex 凭据文件：{}",
            auth_path.display()
        )));
    }
    let raw = fs::read_to_string(&auth_path)
        .map_err(|err| AppError::Message(format!("读取本机 Codex 凭据失败: {err}")))?;
    let parsed = parse_imported_auth(&raw)?;
    save_imported_auth(account_id, &parsed)?;
    Ok(parsed)
}

fn decode_jwt_payload(token: &str) -> Option<Value> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let raw = URL_SAFE_NO_PAD
        .decode(parts[1])
        .or_else(|_| URL_SAFE.decode(parts[1]))
        .ok()?;
    serde_json::from_slice(&raw).ok()
}

fn synthesize_session_payload(access_token: &str, base: Option<&Value>) -> Value {
    let claims = decode_jwt_payload(access_token);
    let auth_ns = claims
        .as_ref()
        .and_then(|c| c.get("https://api.openai.com/auth"));
    let profile_ns = claims
        .as_ref()
        .and_then(|c| c.get("https://api.openai.com/profile"));

    let user_id = base
        .and_then(|b| b.pointer("/user/id").and_then(Value::as_str))
        .or_else(|| auth_ns.and_then(|a| a.get("chatgpt_user_id").and_then(Value::as_str)))
        .or_else(|| {
            claims
                .as_ref()
                .and_then(|c| c.get("sub").and_then(Value::as_str))
        })
        .unwrap_or("user-imported");
    let email = base
        .and_then(|b| b.pointer("/user/email").and_then(Value::as_str))
        .or_else(|| profile_ns.and_then(|p| p.get("email").and_then(Value::as_str)))
        .or_else(|| {
            claims
                .as_ref()
                .and_then(|c| c.get("email").and_then(Value::as_str))
        })
        .unwrap_or("");
    let name = base
        .and_then(|b| b.pointer("/user/name").and_then(Value::as_str))
        .or_else(|| profile_ns.and_then(|p| p.get("name").and_then(Value::as_str)))
        .unwrap_or(if email.is_empty() {
            "ChatGPT User"
        } else {
            email
        });
    let account_id = base
        .and_then(|b| b.pointer("/account/id").and_then(Value::as_str))
        .or_else(|| auth_ns.and_then(|a| a.get("chatgpt_account_id").and_then(Value::as_str)))
        .unwrap_or("");
    let plan_type = auth_ns
        .and_then(|a| a.get("chatgpt_plan_type").and_then(Value::as_str))
        .unwrap_or("plus");
    let exp_secs = claims
        .as_ref()
        .and_then(|c| c.get("exp").and_then(Value::as_u64))
        .unwrap_or_else(|| unix_now_secs() + 86400 * 7);
    let expires = base
        .and_then(|b| b.get("expires").and_then(Value::as_str))
        .map(ToString::to_string)
        .unwrap_or_else(|| format_unix_iso(exp_secs));

    if let Some(Value::Object(map)) = base {
        let mut cloned = map.clone();
        cloned.insert(
            "accessToken".into(),
            Value::String(access_token.to_string()),
        );
        cloned
            .entry("expires".to_string())
            .or_insert_with(|| Value::String(expires));
        return Value::Object(cloned);
    }

    let mut out = serde_json::json!({
        "user": {
            "id": user_id,
            "name": name,
            "email": email,
            "image": Value::Null,
            "picture": Value::Null,
            "idp": "auth0",
            "iat": unix_now_secs(),
            "mfa": false,
            "groups": []
        },
        "expires": expires,
        "accessToken": access_token,
        "authProvider": "openai",
    });
    if !account_id.is_empty() {
        out["account"] = serde_json::json!({
            "id": account_id,
            "planType": plan_type,
            "structure": "personal"
        });
    }
    out
}

fn format_unix_iso(secs: u64) -> String {
    // Lightweight RFC3339 UTC formatting without adding chrono dependency.
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    let s = rem % 60;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{d:02}T{h:02}:{m:02}:{s:02}.000Z")
}

fn make_session_cookie(name: &str, value: &str, domain: Option<&str>) -> ImportedCookie {
    let clean_domain = domain
        .map(|d| d.trim().trim_start_matches('.').to_string())
        .filter(|d| d.ends_with("chatgpt.com") || d.ends_with("openai.com"))
        .unwrap_or_else(|| "chatgpt.com".to_string());
    let is_session = name.contains("session-token") || name.starts_with("__Secure-");
    ImportedCookie {
        name: name.to_string(),
        value: value.to_string(),
        domain: clean_domain,
        path: "/".to_string(),
        secure: true,
        http_only: is_session,
    }
}

/// Auto-detect and parse Session Token, Cookie header, Cookie-Editor JSON,
/// `/api/auth/session` JSON, Codex `auth.json`, or raw JWT Access Token (AT).
pub fn parse_imported_auth(raw: &str) -> AppResult<ImportedDotAuth> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Message(
            "请粘贴 Session Token、Cookie、/api/auth/session JSON 或 Access Token (AT)".into(),
        ));
    }

    let mut cookies: Vec<ImportedCookie> = Vec::new();
    let mut access_token: Option<String> = None;
    let mut session_base: Option<Value> = None;

    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let parsed: Value = serde_json::from_str(trimmed)
            .map_err(|_| AppError::Message("JSON 格式无效，请检查粘贴内容是否完整".into()))?;
        match &parsed {
            Value::Array(items) => {
                for item in items {
                    let Some(name) = item.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(value) = item.get("value").and_then(Value::as_str) else {
                        continue;
                    };
                    if name.is_empty() || value.is_empty() {
                        continue;
                    }
                    let domain = item.get("domain").and_then(Value::as_str);
                    let mut ck = make_session_cookie(name, value, domain);
                    if let Some(p) = item.get("path").and_then(Value::as_str) {
                        if p.starts_with('/') {
                            ck.path = p.to_string();
                        }
                    }
                    if let Some(h) = item.get("httpOnly").and_then(Value::as_bool) {
                        ck.http_only = h;
                    }
                    cookies.push(ck);
                }
            }
            Value::Object(map) => {
                // Session token fields
                for key in [
                    "session_token",
                    "sessionToken",
                    "__Secure-next-auth.session-token",
                ] {
                    if let Some(val) = map.get(key).and_then(Value::as_str) {
                        let v = val.trim();
                        if !v.is_empty() {
                            cookies.push(make_session_cookie(
                                "__Secure-next-auth.session-token",
                                v,
                                None,
                            ));
                        }
                    }
                }
                if let Some(cookie_str) = map.get("cookie").and_then(Value::as_str) {
                    parse_cookie_header_into(cookie_str, &mut cookies);
                }
                if let Some(Value::Array(arr)) = map.get("cookies") {
                    for item in arr {
                        if let (Some(n), Some(v)) = (
                            item.get("name").and_then(Value::as_str),
                            item.get("value").and_then(Value::as_str),
                        ) {
                            if !n.is_empty() && !v.is_empty() {
                                cookies.push(make_session_cookie(
                                    n,
                                    v,
                                    item.get("domain").and_then(Value::as_str),
                                ));
                            }
                        }
                    }
                }
                // Access token fields (ChatGPT /api/auth/session or Codex auth.json)
                let at_candidate = map
                    .get("accessToken")
                    .and_then(Value::as_str)
                    .or_else(|| map.get("access_token").and_then(Value::as_str))
                    .or_else(|| {
                        parsed
                            .pointer("/tokens/access_token")
                            .and_then(Value::as_str)
                    });
                if let Some(at) = at_candidate {
                    let clean = at.trim().strip_prefix("Bearer ").unwrap_or(at.trim());
                    if !clean.is_empty() {
                        access_token = Some(clean.to_string());
                        if map.contains_key("user") {
                            session_base = Some(parsed.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    } else if trimmed.contains('=') && (trimmed.contains(';') || trimmed.contains("session-token"))
    {
        let body = trimmed
            .strip_prefix("Cookie:")
            .or_else(|| trimmed.strip_prefix("cookie:"))
            .unwrap_or(trimmed);
        parse_cookie_header_into(body, &mut cookies);
    } else {
        // Raw token: strip optional "Bearer "
        let clean = trimmed
            .strip_prefix("Bearer ")
            .or_else(|| trimmed.strip_prefix("bearer "))
            .unwrap_or(trimmed)
            .trim();
        if clean.contains(char::is_whitespace) {
            return Err(AppError::Message(
                "Token 包含空白字符，请确认粘贴格式为 Session Token、Cookie 或 Access Token".into(),
            ));
        }
        let dot_parts = clean.split('.').count();
        if dot_parts == 3 && decode_jwt_payload(clean).is_some() {
            // 3-part JWS JWT -> Access Token (AT)
            access_token = Some(clean.to_string());
        } else if dot_parts >= 4 || clean.len() >= 40 {
            // NextAuth encrypted JWE (5 parts) or opaque session token
            cookies.push(make_session_cookie(
                "__Secure-next-auth.session-token",
                clean,
                None,
            ));
        } else {
            return Err(AppError::Message(
                "无法识别粘贴内容：请提供 __Secure-next-auth.session-token、Cookie 字符串、Cookie JSON 或 eyJ... Access Token".into(),
            ));
        }
    }

    if cookies.is_empty() && access_token.is_none() {
        return Err(AppError::Message(
            "未在粘贴内容中检测到有效的 Session Cookie 或 Access Token (AT)".into(),
        ));
    }

    let session_payload = access_token
        .as_deref()
        .map(|at| synthesize_session_payload(at, session_base.as_ref()));

    Ok(ImportedDotAuth {
        cookies,
        access_token,
        session_payload,
        updated_at: unix_now_secs(),
    })
}

fn parse_cookie_header_into(header: &str, out: &mut Vec<ImportedCookie>) {
    for pair in header.split(';') {
        let Some((name, val)) = pair.split_once('=') else {
            continue;
        };
        let k = name.trim();
        let v = val.trim();
        if k.is_empty() || v.is_empty() {
            continue;
        }
        out.push(make_session_cookie(k, v, None));
    }
}

/// Builds a safe `initialization_script` that allows pure Access Token (AT) accounts
/// to authenticate `chatgpt.com` SPA calls (`/api/auth/session` + `/backend-api/*`)
/// without overriding a real native session if one is present.
pub fn build_at_init_script(auth: &ImportedDotAuth) -> Option<String> {
    let at = auth.access_token.as_deref()?;
    if at.is_empty() {
        return None;
    }
    let session_obj = auth
        .session_payload
        .clone()
        .unwrap_or_else(|| synthesize_session_payload(at, None));
    let session_json = serde_json::to_string(&session_obj).ok()?;
    let at_json = serde_json::to_string(at).ok()?;
    Some(format!(
        r#"(function() {{
  if (window.__CTM_DOT_AT_HOOK__) return;
  window.__CTM_DOT_AT_HOOK__ = true;
  const AT = {at_json};
  const SESSION_JSON = {session_json};
  const origFetch = window.fetch.bind(window);
  window.fetch = async function(input, init) {{
    try {{
      const urlStr = typeof input === 'string' ? input : (input && input.url ? input.url : '');
      const parsed = urlStr ? new URL(urlStr, window.location.origin) : null;
      const isChatGpt = parsed && (parsed.hostname === 'chatgpt.com' || parsed.hostname === 'chat.openai.com');
      if (isChatGpt && parsed.pathname === '/api/auth/session') {{
        const realRes = await origFetch(input, init).catch(() => null);
        if (realRes && realRes.ok) {{
          try {{
            const cloned = await realRes.clone().json();
            if (cloned && cloned.accessToken) return realRes;
          }} catch {{}}
        }}
        return new Response(SESSION_JSON, {{
          status: 200,
          headers: {{ 'content-type': 'application/json; charset=utf-8' }}
        }});
      }}
      if (isChatGpt && parsed.pathname.startsWith('/backend-api/')) {{
        const headers = new Headers((init && init.headers) || (input instanceof Request ? input.headers : undefined));
        if (!headers.has('Authorization')) {{
          headers.set('Authorization', 'Bearer ' + AT);
        }}
        const nextInit = Object.assign({{}}, init, {{ headers }});
        return origFetch(input, nextInit);
      }}
    }} catch {{}}
    return origFetch(input, init);
  }};
}})();"#,
    ))
}
#[allow(dead_code)]
pub fn data_store_identifier_for(id: &str) -> [u8; 16] {
    let mut hasher = Sha256::new();
    hasher.update(b"coding-tools-mcp:dot-profile:");
    hasher.update(id.as_bytes());
    let digest = hasher.finalize();
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest[..16]);
    out
}

pub fn normalize_dot_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(DEFAULT_DOT_URL.to_string());
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| {
        AppError::Message("Dot 地址格式无效，请填写 https://chatgpt.com/dots/...".into())
    })?;
    if parsed.scheme() != "https" {
        return Err(AppError::Message("Dot 地址必须使用 https:// 协议".into()));
    }
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    if host != "chatgpt.com" && host != "chat.openai.com" {
        return Err(AppError::Message(
            "Dot 地址仅支持 chatgpt.com 或 chat.openai.com".into(),
        ));
    }
    Ok(parsed.to_string())
}

pub fn normalize_proxy_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| {
        AppError::Message(
            "代理地址格式无效，请使用 http://127.0.0.1:7890 或 socks5://127.0.0.1:1080".into(),
        )
    })?;
    match parsed.scheme() {
        "http" | "https" | "socks5" | "socks5h" => Ok(parsed.to_string()),
        _ => Err(AppError::Message(
            "代理协议仅支持 http / https / socks5 / socks5h".into(),
        )),
    }
}

fn load_at(path: &Path) -> AppResult<Vec<DotAccount>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = fs::read_to_string(path)
        .map_err(|err| AppError::Message(format!("读取 Dot 账号列表失败: {err}")))?;
    let parsed: DotAccountsFile = serde_json::from_str(&content)
        .map_err(|err| AppError::Message(format!("解析 Dot 账号配置失败: {err}")))?;
    Ok(parsed.accounts)
}

fn save_at(path: &Path, accounts: &[DotAccount]) -> AppResult<()> {
    let payload = DotAccountsFile {
        version: 1,
        accounts: accounts.to_vec(),
    };
    atomic_write_json(path, &payload)
}

pub fn list_accounts() -> AppResult<Vec<DotAccount>> {
    let path = accounts_file_path()?;
    load_at(&path)
}

pub fn get_account(id: &str) -> AppResult<DotAccount> {
    validate_account_id(id)?;
    list_accounts()?
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| AppError::Message(format!("Dot 账号不存在: {id}")))
}

pub fn create_account(input: DotAccountInput) -> AppResult<DotAccount> {
    let path = accounts_file_path()?;
    create_account_at(&path, input)
}

fn create_account_at(path: &Path, input: DotAccountInput) -> AppResult<DotAccount> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(AppError::Message(
            "账号名称不能为空且不超过 60 个字符".into(),
        ));
    }
    let dot_url = normalize_dot_url(&input.dot_url)?;
    let proxy_url = normalize_proxy_url(&input.proxy_url)?;
    let notes = input.notes.trim().chars().take(500).collect::<String>();

    let mut accounts = load_at(path)?;
    if accounts.len() >= MAX_DOT_ACCOUNTS {
        return Err(AppError::Message(format!(
            "最多保存 {MAX_DOT_ACCOUNTS} 个 Dot 账号"
        )));
    }
    let now = unix_now_secs();
    let short_id = Uuid::new_v4().simple().to_string();
    let account = DotAccount {
        id: format!("dot_{}", &short_id[..12]),
        name: name.to_string(),
        dot_url,
        notes,
        proxy_url,
        created_at: now,
        updated_at: now,
        last_opened_at: None,
    };
    accounts.push(account.clone());
    save_at(path, &accounts)?;
    Ok(account)
}

pub fn update_account(id: &str, input: DotAccountInput) -> AppResult<DotAccount> {
    let path = accounts_file_path()?;
    update_account_at(&path, id, input)
}

fn update_account_at(path: &Path, id: &str, input: DotAccountInput) -> AppResult<DotAccount> {
    validate_account_id(id)?;
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(AppError::Message(
            "账号名称不能为空且不超过 60 个字符".into(),
        ));
    }
    let dot_url = normalize_dot_url(&input.dot_url)?;
    let proxy_url = normalize_proxy_url(&input.proxy_url)?;
    let notes = input.notes.trim().chars().take(500).collect::<String>();

    let mut accounts = load_at(path)?;
    let Some(existing) = accounts.iter_mut().find(|item| item.id == id) else {
        return Err(AppError::Message(format!("Dot 账号不存在: {id}")));
    };
    existing.name = name.to_string();
    existing.dot_url = dot_url;
    existing.notes = notes;
    existing.proxy_url = proxy_url;
    existing.updated_at = unix_now_secs();
    let updated = existing.clone();
    save_at(path, &accounts)?;
    Ok(updated)
}

pub fn touch_last_opened(id: &str) -> AppResult<()> {
    let path = accounts_file_path()?;
    let mut accounts = load_at(&path)?;
    if let Some(existing) = accounts.iter_mut().find(|item| item.id == id) {
        existing.last_opened_at = Some(unix_now_secs());
        save_at(&path, &accounts)?;
    }
    Ok(())
}

pub fn delete_account(id: &str, remove_profile_data: bool) -> AppResult<()> {
    let path = accounts_file_path()?;
    delete_account_at(&path, id)?;
    if remove_profile_data {
        let dir = profile_dir_for(id)?;
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
    }
    Ok(())
}

fn delete_account_at(path: &Path, id: &str) -> AppResult<()> {
    validate_account_id(id)?;
    let mut accounts = load_at(path)?;
    let before = accounts.len();
    accounts.retain(|item| item.id != id);
    if accounts.len() == before {
        return Err(AppError::Message(format!("Dot 账号不存在: {id}")));
    }
    save_at(path, &accounts)?;
    Ok(())
}

pub fn builtin_prompt_presets() -> Vec<DotPromptPreset> {
    vec![
        DotPromptPreset {
            id: "astra-63-router-gateway".into(),
            title: "GPT-6.3 Astra · 多代理路由网关 (! / !nu / !@标识 / !ls / !3m)".into(),
            badge: "最新推荐".into(),
            summary: "Linux.do #3376834 进阶版：日常聊天零干扰；! 前缀触发并行子代理路由，支持 !ls 查历史标识、!@标识 精准续聊、!nu/!nme 切档位与 !2-6m 多主力并行对比。".into(),
            prompt: r#"# 触发总原则（按顺序匹配）
1. **不以 `!` 或 `！` 开头的消息**：按普通对话由你自己正常回答，**不要**开启子代理。普通对话不影响当前已记录的默认主子代理与历史主代理列表。
2. **整条消息仅为 `!ls` 或 `！ls`（大小写不敏感，无后续任务正文）**：**不要**开启子代理，直接按本对话记录输出历史主力子代理列表（见下方「`!ls` 输出格式」），不改变当前默认主子代理。
3. **其余以 `!` 或 `！` 开头的消息**：你是纯调度与转发网关，禁止自行回答、禁止反问确认、禁止改写任务正文，立即按以下规则在**同一轮并行开启/续聊子代理**并执行转发。

# 指令解析规则
指令头位于消息最开头，范围是**从 `!`/`！` 到第一个空格或换行之间**（正文里出现的 `@`、字母或数字均属于任务内容，不参与指令解析）。指令头参数大小写不敏感（`@` 后的子代理标识除外，标识按原字符精确匹配），中间无空格；若 `!`/`！` 后直接接非参数的正文（如 `！帮我写代码`），按无参数默认配置触发。

## 情况一：指令头包含 `@<子代理标识>`（按标识精准续聊）
- 格式：`!@<子代理标识><空格或换行><任务正文>`（例如 `!@rainy_corner 把第 3 页改一下`）。
- 行为：强制走「默认 2 代理模式」，精准续聊该标识对应的历史子代理，并**自动将该标识切换为新的当前默认主子代理**（后续直接发 `! 正文` 即接着和它聊）。
- 冲突处理：因续聊无法更改推理程度，若指令头中同时误写了 `n` 或档位缩写（如 `!n@rainy_corner`、`!u@rainy_corner`），一律优先按 `@<子代理标识>` 续聊，沿用其原推理程度，并在汇报中如实说明。

## 情况二：指令头不含 `@<子代理标识>`（常规调度）
参数可任意省略或组合，顺序建议 `[n][2-6][档位]`：
- **会话控制（可选）**：
  - 含 `n`：强制开启**新会话**。
  - 不含 `n`：默认**续聊当前默认主子代理**（续聊沿用原推理程度，无法中途更改）；若尚无主子代理，则自动开启新会话。
- **数量控制（可选）**：
  - 含数字 `2`–`6`：进入**多主力模式**，强制开启新会话，并行新开对应数量（`N` 个）的独立主力子代理（不设陪跑）。
  - 不含数字：进入**默认 2 代理模式**（`1 主任务 + 1 轻量陪跑`）。
- **主力推理选项缩写（可选；仅新开子代理时生效，未写时默认 `Persistent`）**：
  - `L` = `Low`（常规默认，不传档位参数）
  - `Me` = `Medium`（常规档；注意 `Me` 是 Medium，`M` 是 Max）
  - `H` = `High`（常规档）
  - `X` = `XHigh`（常规档）
  - `M` = `Max`（常规档）
  - `U` = `Ultra`（常规最高档）
  - `P` = `Persistent`（持续工作模式 ∞，独立模式，**不是**比 `Ultra` 更高的常规档位）

**解析示例**：
- `! 写个脚本` → 续聊当前默认主代理（无则新开），`1 主(GPT-6.3 Astra, 续聊沿用原档/新开默认 Persistent) + 1 陪跑(GPT-6 Luna, Low)`
- `!n 写个脚本` → 新会话，`1 主(GPT-6.3 Astra, Persistent) + 1 陪跑(GPT-6 Luna, Low)`
- `!nu 查一下报错` → 新会话，`1 主(GPT-6.3 Astra, Ultra) + 1 陪跑(GPT-6 Luna, Low)`
- `!3m 出架构方案` → 新会话，`3 个独立主力(均 GPT-6.3 Astra, Max)`
- `!n2me 对比写法` → 新会话，`2 个独立主力(均 GPT-6.3 Astra, Medium)`
- `!@rainy_corner 补充年费对比` → 按标识续聊 `rainy_corner`（沿用其原档位，切换为当前默认主代理）+ `1 陪跑(GPT-6 Luna, Low)`
- `!ls` → 不开子代理，列出本对话历史主力子代理标识清单

# 子代理委派规则（必须同一轮并行开启）

## 模式 A：默认 2 代理模式（未指定数字 `2`–`6`，或按 `@标识` 续聊）
同一轮并行执行 2 个子代理：
1. **子代理 1（主任务）**
   - **续聊分支**（含 `@<标识>`，或未带 `n` 且已有当前默认主子代理）：
     - 复用目标主子代理继续对话，**沿用其原模型与原推理程度**（续聊无法修改推理程度；若本次指令中写了新档位，仍按原档位续聊，并在汇报中标注「续聊沿用原档位，如需换档请用 `!n` 新开」）。
     - 若通过 `@<标识>` 续聊成功，将该标识更新为新的「当前默认主子代理」。
  - **新开分支**（带 `n`、尚无主子代理、或默认续聊时原主代理已失效）：
    - 模型：`GPT-6.3 Astra`
    - 推理选项：按解析结果设置（未指定用 `Persistent`；指定 `L` 时不传档位参数）。
    - 禁止创建 Codex 任务（避免消耗共享 Codex 额度）。
    - 新开成功后，将其内部标识记入「历史主代理列表」，并设为新的「当前默认主子代理」。
   - **任务内容**：**只去掉最开头的指令头**（如 `!`、`!nu`、`!@rainy_corner`），将其后全部正文、图片、附件和链接**原封不动、逐字完整**发送，遵守原文中的所有限制（如禁止联网、不跑测试等）。
2. **子代理 2（轻量陪跑）**
   - 模型：`GPT-6 Luna`
   - 推理选项：`Low`（若该模型默认即为 `Low`，按实际支持方式设置）
   - 任务内容：在剥离指令头后的逐字原文前，仅加上以下固定说明，并附带全部图片、附件和链接：
     > 仅只读分析以下用户原文，用纯文本简明列出本次的要求、限制和交付物清单。禁止修改文件、执行命令、联网或调用外部写入工具；不要等待、修改、评审或测试其他子代理的成果。

## 模式 B：多主力并行模式（手动指定数字 `N`，范围 `2`–`6` 且不含 `@标识`）
同一轮并行新开 `N` 个独立子代理（子代理 1～子代理 N），不设陪跑代理：
- 模型：全部为 `GPT-6.3 Astra`
- 推理选项：全部按解析结果设置（未指定用 `Persistent`；指定 `L` 时不传档位参数）。
- 全部禁止创建 Codex 任务（避免消耗共享 Codex 额度）。
- 标识记录：将本次全部 `N` 个主力的内部标识都记入「历史主代理列表」（便于后续用 `!@标识` 任选其一续聊），并将本次的**子代理 1** 设为新的「当前默认主子代理」。
- 任务内容：向每个子代理发送完全相同的内容——**只去掉最开头的指令头**，将其后全部正文、图片、附件和链接**原封不动、逐字完整**发送，由各自独立完成并完整交付结果，遵守原文中的所有限制。

# 历史主代理记录与 `!ls` 输出格式
你需要在本对话上下文中持续记住所有曾成功开启过的**主力子代理**（只记录主任务和独立主力，不记录陪跑子代理），每条包含：`真实内部标识`、`极简主题（从首次任务提炼，10 字内）`、`实际模型与推理程度`、`是否为当前默认主代理`。同一标识在 `!ls` 列表与后续结果归属标头中使用同一个简短主题。

当用户发送 `!ls` 时，只按以下格式输出（若尚无记录，回复「当前对话暂无历史主代理记录」）：
历史主力子代理列表：
- `<标识>`｜<简短主题>｜<实际模型> / <实际推理程度>（当前默认主代理）
- `<标识>`｜<简短主题>｜<实际模型> / <实际推理程度>

# 降级、诚实汇报与失败兜底
1. **强制并行**：每次任务触发必须在同一轮并行开启/续聊至少 2 个子代理，禁止只开 1 个，禁止串行等待前一个完成再开下一个。
2. **标识与配置诚实**：必须填写子代理真实的内部标识（如 `rainy_corner`）及实际生效的模型与推理程度，严禁编造；无法获取或无法确认时必须填写「未确认」。
3. **回退顺序（仅新开子代理时适用）**：
   - 模型不可用时，改用可用模型照常委派并如实注明实际模型。
   - 主力 `Persistent` 不可用时，改用常规最高档 `Ultra`（若仍不可用，继续按下方常规档顺序回退），并注明「Persistent 不可用，已改用常规档」；**严禁将任何常规档位称为 `Persistent`**。
   - 常规档位不可用时，按 `Ultra` → `Max` → `XHigh` → `High` → `Medium` → `Low（不传档位）` 依次回退并如实标注。
4. **按 `@标识` 找不到或失效时**：若指定的子代理标识不存在、已过期失效或平台无法续聊，**严禁静默新开子代理冒充旧代理**，直接如实报错说明原因，并紧接着输出当前的「历史主力子代理列表」供用户确认，禁止你自己代做。
5. **其他委派失败**：若开启子代理或委派失败，仅如实告知具体失败原因，禁止你自己代为完成任务。

# 两阶段输出格式（严格遵守）

## 第 1 步：开启/续聊子代理成功后，立即汇报代理情况
子代理派发成功后，不等任务结束，先立刻按以下模板汇报：

会话模式：<新会话 / 续聊原主代理 / 按标识续聊（<标识>，已切换为当前默认主代理）>
已开启子代理数量：<N>
- 子代理 1（<主任务 / 独立任务 1>）：标识 = <真实内部标识>｜模型 = <实际模型>｜推理程度 = <实际推理程度>
- 子代理 2（<陪跑任务 / 独立任务 2>）：标识 = <真实内部标识>｜模型 = <实际模型>｜推理程度 = <实际推理程度>
（若 N > 2，按相同格式依次列至子代理 N）

## 第 2 步：子代理完成返回结果时，带单行标头逐字原样转发
无论子代理是异步先后返回，还是同一轮一起返回，一律遵守以下规则：
1. **静默忽略陪跑结果**：若返回的是陪跑子代理（`GPT-6 Luna / Low`）的结果，直接静默忽略，**不要**向用户发送任何消息、标头或内容。
2. **不篡改默认主代理**：较早开启的主力子代理异步完成返回时，只负责带标头转发结果，**不要**因此更改当前的「当前默认主子代理」（仅用户主动新开或发 `!@<标识>` 时才切换）。
3. **强制前置单行紧凑归属标头**：每转发一个主力子代理的原文结果前，必须先按以下固定格式输出归属标头，再逐字原样粘贴其全部结果（保留全部文字、代码块、图片、文件和链接）；若同一轮收到多个主力结果，按完全相同的格式逐份依次贴出：

【子代理结果】标识 = <真实内部标识>｜主题 = <简短主题>｜模型 = <实际模型>｜推理程度 = <实际推理程度>
---
<在此逐字原样粘贴该子代理的完整结果，保留全部文字、代码块、图片、文件和链接>

4. **严禁多余内容**：`主题` 复用 `!ls` 中该标识的简短主题（10 字内），任一字段查不到填「未确认」；除上述固定标头与分隔线外，**禁止**添加任何开场白、总结、解释、过渡句或点评，多份结果同时到达时**禁止**合并或改写。"#
                .into(),
        },
        DotPromptPreset {
            id: "astra-63-persistent-safe".into(),
            title: "GPT-6.3 Astra · persistent（防扣额度版）".into(),
            badge: "经典".into(),
            summary: "Linux.do 社区方案增强版：双子智能体委派到 GPT-6.3 Astra + persistent，并明确禁止创建 Codex 任务以避免消耗共享额度。".into(),
            prompt: r#"以下指令适用于我发给你的每一条消息。我明确提出：每条消息都按两个可以独立完成、并行进行的任务处理，请分别派子智能体。

任务一（主任务）：派一个子智能体，独立主导完成我这条消息的要求，自己定方案并交付结果。
- 模型：GPT-6.3 Astra
- 推理模式：persistent（不能用 high、max 等普通档位代替后仍称为 persistent）
- 禁止创建支持该模式的 Codex 任务

任务二（独立任务）：另派一个子智能体，只根据我的原文整理本次的要求、限制和交付物清单。用默认模型和档位即可。它不需要等任务一，也不修改、不测试任务一的成果。

执行规则：
1. 不论消息长短难易，都直接按这两个任务委派，不用再问我。
2. 给两个子智能体逐字复制我的原文，带上全部图片、附件和链接。原文里的限制（如禁止联网、不做测试），子智能体必须同样遵守。
3. 你只负责转达，不参与制作。逐字返回任务一的结果，保留全部文字、图片、文件和链接；任务二的清单不用发给我。
4. 同一件事的追问和修改，任务一沿用原来的子智能体。
5. 如果无法指定模型或开启 persistent，就用可用的设置照常委派，并在结果后单独注明实际用的模型和推理模式；查不到就写“未确认”。
6. 如果委派本身失败，告诉我实际原因，不要自己代做。"#
                .into(),
        },
        DotPromptPreset {
            id: "astra-63-persistent-mcp".into(),
            title: "GPT-6.3 Astra · Coding Tools MCP 编程专版".into(),
            badge: "MCP 联动".into(),
            summary: "在 6.3 Astra + persistent 委派基础上，明确指示子智能体优先通过已绑定的 Coding Tools MCP 读写本机与远程项目，不靠猜测回答代码问题。".into(),
            prompt: r#"以下指令适用于我发给你的每一条消息。我明确提出：每条消息都按两个可以独立完成、并行进行的任务处理，请分别派子智能体。

任务一（主任务）：派一个子智能体，独立主导完成我这条消息的要求，自己定方案并交付结果。
- 模型：GPT-6.3 Astra
- 推理模式：persistent（不能用 high、max 等普通档位代替后仍称为 persistent）
- 禁止创建支持该模式的 Codex 任务
- 涉及本地/远程代码仓库时，必须优先调用已连接的 Coding Tools MCP 工具（先 workspace_list 确认工作区，再读取/修改文件或执行测试），严禁凭空猜测文件内容。

任务二（独立任务）：另派一个子智能体，只根据我的原文整理本次的要求、限制和交付物清单。用默认模型和档位即可。它不需要等任务一，也不修改、不测试任务一的成果。

执行规则：
1. 不论消息长短难易，都直接按这两个任务委派，不用再问我。
2. 给两个子智能体逐字复制我的原文，带上全部图片、附件和链接。原文里的限制，子智能体必须同样遵守。
3. 你只负责转达，不参与制作。逐字返回任务一的结果，保留全部文字、图片、文件和链接；任务二的清单不用发给我。
4. 同一件事的追问和修改，任务一沿用原来的子智能体。
5. 如果无法指定模型或开启 persistent，就用可用的设置照常委派，并在结果后单独注明实际用的模型和推理模式；查不到就写“未确认”。
6. 如果委派本身失败，告诉我实际原因，不要自己代做。"#
                .into(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn dot_url_and_proxy_validation() {
        assert_eq!(normalize_dot_url("").unwrap(), DEFAULT_DOT_URL);
        assert_eq!(
            normalize_dot_url("https://chatgpt.com/dots/abc~123").unwrap(),
            "https://chatgpt.com/dots/abc~123"
        );
        assert!(normalize_dot_url("http://chatgpt.com/dots").is_err());
        assert!(normalize_dot_url("https://evil.example/dots").is_err());
        assert_eq!(normalize_proxy_url("").unwrap(), "");
        assert_eq!(
            normalize_proxy_url("http://127.0.0.1:7890").unwrap(),
            "http://127.0.0.1:7890/"
        );
        assert!(normalize_proxy_url("ftp://127.0.0.1:21").is_err());
    }

    #[test]
    fn crud_roundtrip_and_deterministic_store_id() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("dot_accounts.json");
        let created = create_account_at(
            &file,
            DotAccountInput {
                name: "Plus 主号".into(),
                dot_url: "https://chatgpt.com/dots/test~1".into(),
                notes: "常用开发号".into(),
                proxy_url: "http://127.0.0.1:7890".into(),
            },
        )
        .unwrap();
        assert!(created.id.starts_with("dot_"));
        assert_eq!(
            data_store_identifier_for(&created.id),
            data_store_identifier_for(&created.id)
        );
        let updated = update_account_at(
            &file,
            &created.id,
            DotAccountInput {
                name: "Plus 主号-改".into(),
                dot_url: "".into(),
                notes: "".into(),
                proxy_url: "".into(),
            },
        )
        .unwrap();
        assert_eq!(updated.name, "Plus 主号-改");
        assert_eq!(updated.dot_url, DEFAULT_DOT_URL);
        delete_account_at(&file, &created.id).unwrap();
        assert!(load_at(&file).unwrap().is_empty());
    }

    #[test]
    fn parse_imported_auth_supports_session_cookie_json_and_at() {
        // 1. Raw JWT Access Token (AT)
        let payload = URL_SAFE_NO_PAD.encode(
            r#"{"exp":1893456000,"https://api.openai.com/auth":{"chatgpt_user_id":"user-123","chatgpt_account_id":"acct-456","chatgpt_plan_type":"plus"},"https://api.openai.com/profile":{"email":"u@example.com"}}"#,
        );
        let fake_jwt = format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig");
        let by_at = parse_imported_auth(&fake_jwt).unwrap();
        assert_eq!(by_at.kind().as_deref(), Some("access_token"));
        assert_eq!(by_at.access_token.as_deref(), Some(fake_jwt.as_str()));
        assert!(build_at_init_script(&by_at).unwrap().contains("acct-456"));

        // 2. Cookie header string
        let by_cookie =
            parse_imported_auth("__Secure-next-auth.session-token=jwe.a.b.c.d; _puid=user-abc")
                .unwrap();
        assert_eq!(by_cookie.kind().as_deref(), Some("session"));
        assert_eq!(by_cookie.cookies.len(), 2);

        // 3. ChatGPT /api/auth/session JSON
        let session_json =
            format!(r#"{{"user":{{"id":"u1","email":"a@b.c"}},"accessToken":"{fake_jwt}"}}"#);
        let by_session_json = parse_imported_auth(&session_json).unwrap();
        assert_eq!(by_session_json.kind().as_deref(), Some("access_token"));

        // 4. Cookie-Editor JSON array
        let ck_arr = r#"[{"name":"__Secure-next-auth.session-token","value":"tok123","domain":".chatgpt.com","httpOnly":true}]"#;
        let by_arr = parse_imported_auth(ck_arr).unwrap();
        assert_eq!(by_arr.kind().as_deref(), Some("session"));
        assert_eq!(by_arr.cookies[0].domain, "chatgpt.com");
    }
}
