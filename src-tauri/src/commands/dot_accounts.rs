use std::fs;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::webview::cookie::Cookie;
use tauri::webview::{Color, NewWindowResponse, WebviewBuilder, WebviewWindowBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, Url, WebviewUrl};

use crate::dot_accounts::{
    self, DotAccount, DotAccountInput, DotAccountView, DotPromptPreset, ImportDotAuthResult,
    ImportedCookie, CHATGPT_HOME_URL, CHATGPT_PERSONALIZATION_URL,
};
use crate::dot_room::{
    self, DotActivityTopicDetailView, DotActivityTopicView, DotAutomationView, DotConnectorView,
    DotCustomInstructionsView, DotDispatchTargetOutcome, DotEnvironmentStatusView,
    DotLibraryFileView, DotMultiDispatchRequest, DotRoomLatestPeek, DotRoomMessageView,
    DotRoomSendRequest, DotRoomSyncSnapshot, DotRoomUploadInput, DotWorkspaceChangeDetail,
    DotWorkspaceChangeEntry, DotWorkspaceFileEntry, InstallMcpConnectorRequest, OfficialDotInfo,
};
use crate::error::{AppError, AppResult};

static ACTIVE_EMBEDDED_ID: Mutex<Option<String>> = Mutex::new(None);

#[cfg(target_os = "windows")]
const CLEAN_DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36 Edg/136.0.0.0";
#[cfg(target_os = "macos")]
const CLEAN_DESKTOP_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.4 Safari/605.1.15";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const CLEAN_DESKTOP_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotWebviewBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn embed_label(id: &str) -> String {
    format!("dot-embed-{id}")
}

fn popout_label(id: &str) -> String {
    format!("dot-win-{id}")
}

fn parse_external_url(raw: &str) -> AppResult<Url> {
    Url::parse(raw).map_err(|err| AppError::Message(format!("无效的目标网址: {err}")))
}

fn validate_bounds(bounds: DotWebviewBounds) -> AppResult<Rect> {
    if !bounds.x.is_finite()
        || !bounds.y.is_finite()
        || !bounds.width.is_finite()
        || !bounds.height.is_finite()
        || bounds.width < 120.0
        || bounds.height < 120.0
    {
        return Err(AppError::Message("Dot 视口尺寸过小或无效".into()));
    }
    Ok(Rect {
        position: LogicalPosition::new(bounds.x.max(0.0), bounds.y.max(0.0)).into(),
        size: LogicalSize::new(bounds.width, bounds.height).into(),
    })
}

const NEXTAUTH_SESSION_COOKIE: &str = "__Secure-next-auth.session-token";
/// Chromium / Edge WebView2 silently drops cookies when `name.len() + value.len() > 4096`.
/// NextAuth natively reassembles `<name>.0`, `<name>.1`, ... chunks when each value <= 3800 bytes.
const WEBVIEW2_COOKIE_CHUNK_BYTES: usize = 3800;

fn build_tauri_cookie(
    name: String,
    value: String,
    domain: &str,
    path: &str,
    secure: bool,
    http_only: bool,
) -> Cookie<'static> {
    let clean_domain = domain.trim_start_matches('.').to_string();
    Cookie::build((name, value))
        .domain(clean_domain)
        .path(path.to_string())
        .secure(secure)
        .http_only(http_only)
        .same_site(tauri::webview::cookie::SameSite::Lax)
        .max_age(tauri::webview::cookie::time::Duration::days(30))
        .build()
}

fn expand_cookies_for_webview2(cookies: &[ImportedCookie]) -> Vec<Cookie<'static>> {
    let mut out = Vec::new();
    for ck in cookies {
        let needs_chunking = ck.name == NEXTAUTH_SESSION_COOKIE
            && ck.name.len() + ck.value.len() > 3950
            && ck.value.is_ascii();
        if needs_chunking {
            for (idx, chunk) in ck
                .value
                .as_bytes()
                .chunks(WEBVIEW2_COOKIE_CHUNK_BYTES)
                .enumerate()
            {
                if let Ok(piece) = std::str::from_utf8(chunk) {
                    out.push(build_tauri_cookie(
                        format!("{}.{idx}", ck.name),
                        piece.to_string(),
                        &ck.domain,
                        &ck.path,
                        ck.secure,
                        ck.http_only,
                    ));
                }
            }
        } else {
            out.push(build_tauri_cookie(
                ck.name.clone(),
                ck.value.clone(),
                &ck.domain,
                &ck.path,
                ck.secure,
                ck.http_only,
            ));
        }
    }
    out
}

fn apply_cookies_to_webview<R: tauri::Runtime>(wv: &tauri::Webview<R>, cookies: &[ImportedCookie]) {
    for cookie in expand_cookies_for_webview2(cookies) {
        let _ = wv.set_cookie(cookie);
    }
}

fn apply_cookies_to_window<R: tauri::Runtime>(
    win: &tauri::WebviewWindow<R>,
    cookies: &[ImportedCookie],
) {
    for cookie in expand_cookies_for_webview2(cookies) {
        let _ = win.set_cookie(cookie);
    }
}

fn build_account_view(app: &AppHandle, account: DotAccount) -> AppResult<DotAccountView> {
    let profile_dir = dot_accounts::profile_dir_for(&account.id)?;
    let pop_label = popout_label(&account.id);
    let emb_label = embed_label(&account.id);
    let imported = dot_accounts::load_imported_auth(&account.id);
    let auth_kind = imported.as_ref().and_then(|a| a.kind());
    let auth_expires_at = imported.as_ref().and_then(|a| a.expires_at_unix());
    let active_id = ACTIVE_EMBEDDED_ID
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();

    let (status, current_url) = if let Some(win) = app.get_webview_window(&pop_label) {
        ("popout".to_string(), win.url().ok().map(|u| u.to_string()))
    } else if let Some(wv) = app.get_webview(&emb_label) {
        let state = if active_id.as_deref() == Some(account.id.as_str()) {
            "active"
        } else {
            "background"
        };
        (state.to_string(), wv.url().ok().map(|u| u.to_string()))
    } else {
        ("hibernated".to_string(), None)
    };

    Ok(DotAccountView {
        id: account.id,
        name: account.name,
        dot_url: account.dot_url,
        notes: account.notes,
        proxy_url: account.proxy_url,
        created_at: account.created_at,
        updated_at: account.updated_at,
        last_opened_at: account.last_opened_at,
        profile_dir: profile_dir.to_string_lossy().to_string(),
        status,
        current_url,
        auth_kind,
        auth_expires_at,
    })
}

fn close_embedded(app: &AppHandle, id: &str) {
    if let Some(wv) = app.get_webview(&embed_label(id)) {
        let _ = wv.close();
    }
    let mut active = ACTIVE_EMBEDDED_ID.lock().unwrap_or_else(|p| p.into_inner());
    if active.as_deref() == Some(id) {
        *active = None;
    }
}

fn close_popout(app: &AppHandle, id: &str) {
    if let Some(win) = app.get_webview_window(&popout_label(id)) {
        let _ = win.close();
    }
}

pub fn close_all_dot_popout_windows(app: &AppHandle) {
    for (label, win) in app.webview_windows() {
        if label.starts_with("dot-win-") {
            let _ = win.close();
        }
    }
}

pub fn hide_all_embedded_sync(app: &AppHandle) {
    for (label, wv) in app.webviews() {
        if label.starts_with("dot-embed-") {
            let _ = wv.hide();
        }
    }
    let mut active = ACTIVE_EMBEDDED_ID.lock().unwrap_or_else(|p| p.into_inner());
    *active = None;
}

#[tauri::command]
pub async fn list_dot_accounts(app: AppHandle) -> AppResult<Vec<DotAccountView>> {
    let accounts = dot_accounts::list_accounts()?;
    accounts
        .into_iter()
        .map(|acc| build_account_view(&app, acc))
        .collect()
}

#[tauri::command]
pub async fn create_dot_account(
    app: AppHandle,
    input: DotAccountInput,
) -> AppResult<DotAccountView> {
    let account = dot_accounts::create_account(input)?;
    let profile_dir = dot_accounts::profile_dir_for(&account.id)?;
    let _ = fs::create_dir_all(&profile_dir);
    build_account_view(&app, account)
}

#[tauri::command]
pub async fn update_dot_account(
    app: AppHandle,
    id: String,
    input: DotAccountInput,
) -> AppResult<DotAccountView> {
    let previous = dot_accounts::get_account(&id)?;
    let updated = dot_accounts::update_account(&id, input)?;
    if previous.proxy_url != updated.proxy_url {
        // Proxy settings are bound at WebView2 environment creation time.
        close_embedded(&app, &id);
        close_popout(&app, &id);
    }
    build_account_view(&app, updated)
}

#[tauri::command]
pub async fn delete_dot_account(
    app: AppHandle,
    id: String,
    remove_profile_data: bool,
) -> AppResult<()> {
    dot_accounts::validate_account_id(&id)?;
    close_embedded(&app, &id);
    close_popout(&app, &id);
    dot_accounts::delete_account(&id, remove_profile_data)
}

#[tauri::command]
pub async fn activate_dot_webview(
    app: AppHandle,
    id: String,
    bounds: DotWebviewBounds,
) -> AppResult<DotAccountView> {
    let account = dot_accounts::get_account(&id)?;
    let rect = validate_bounds(bounds)?;

    // Avoid dual WebView instances fighting over the same profile directory.
    close_popout(&app, &id);

    // Hide all other embedded Dot WebViews so they remain alive in background.
    for (label, wv) in app.webviews() {
        if label.starts_with("dot-embed-") && label != embed_label(&id) {
            let _ = wv.hide();
        }
    }

    let label = embed_label(&id);
    if let Some(existing) = app.get_webview(&label) {
        existing
            .set_bounds(rect)
            .map_err(|err| AppError::Message(format!("调整 Dot 视图尺寸失败: {err}")))?;
        existing
            .show()
            .map_err(|err| AppError::Message(format!("显示 Dot 视图失败: {err}")))?;
        let _ = existing.set_focus();
    } else {
        let main_window = app
            .get_window("main")
            .ok_or_else(|| AppError::Message("主窗口未就绪，无法挂载 Dot 视图".into()))?;
        let profile_dir = dot_accounts::profile_dir_for(&id)?;
        fs::create_dir_all(&profile_dir)
            .map_err(|err| AppError::Message(format!("创建账号隔离目录失败: {err}")))?;
        let target_url = parse_external_url(&account.dot_url)?;
        let imported_auth = dot_accounts::load_imported_auth(&id);
        let has_cookies = imported_auth
            .as_ref()
            .is_some_and(|a| !a.cookies.is_empty());
        let boot_url = if has_cookies {
            parse_external_url("about:blank")?
        } else {
            target_url.clone()
        };

        #[allow(unused_mut)]
        let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(boot_url))
            .user_agent(CLEAN_DESKTOP_UA)
            .background_color(Color(18, 20, 26, 255))
            .disable_drag_drop_handler()
            .on_new_window(|_url, _features| NewWindowResponse::Allow);
        // Only inject AT fetch-hook when no real session cookie is available;
        // real cookies authenticate SSR & /api/auth/session natively without hydration conflicts.
        if !has_cookies {
            if let Some(script) = imported_auth
                .as_ref()
                .and_then(dot_accounts::build_at_init_script)
            {
                builder = builder.initialization_script(&script);
            }
        }

        #[cfg(target_os = "macos")]
        {
            builder = builder.data_store_identifier(dot_accounts::data_store_identifier_for(&id));
        }
        #[cfg(not(target_os = "macos"))]
        {
            builder = builder.data_directory(profile_dir);
        }

        if !account.proxy_url.is_empty() {
            let proxy = parse_external_url(&account.proxy_url)?;
            builder = builder.proxy_url(proxy);
        }

        let pos = LogicalPosition::new(bounds.x.max(0.0), bounds.y.max(0.0));
        let size = LogicalSize::new(bounds.width, bounds.height);
        let child = main_window
            .add_child(builder, pos, size)
            .map_err(|err| AppError::Message(format!("创建隔离 Dot 视图失败: {err}")))?;
        if let Some(auth) = imported_auth.as_ref() {
            if !auth.cookies.is_empty() {
                apply_cookies_to_webview(&child, &auth.cookies);
                let _ = child.navigate(target_url);
            }
        }
        let _ = child.set_focus();
    }

    {
        let mut active = ACTIVE_EMBEDDED_ID.lock().unwrap_or_else(|p| p.into_inner());
        *active = Some(id.clone());
    }
    let _ = dot_accounts::touch_last_opened(&id);
    let refreshed = dot_accounts::get_account(&id)?;
    build_account_view(&app, refreshed)
}

#[tauri::command]
pub async fn resize_dot_webview(
    app: AppHandle,
    id: String,
    bounds: DotWebviewBounds,
) -> AppResult<()> {
    dot_accounts::validate_account_id(&id)?;
    let rect = validate_bounds(bounds)?;
    if let Some(wv) = app.get_webview(&embed_label(&id)) {
        wv.set_bounds(rect)
            .map_err(|err| AppError::Message(format!("同步 Dot 视图尺寸失败: {err}")))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn hide_all_dot_webviews(app: AppHandle) -> AppResult<()> {
    hide_all_embedded_sync(&app);
    Ok(())
}

#[tauri::command]
pub async fn navigate_dot_webview(app: AppHandle, id: String, target: String) -> AppResult<()> {
    let account = dot_accounts::get_account(&id)?;
    let resolved = match target.as_str() {
        "dot" => account.dot_url.clone(),
        "personalization" => CHATGPT_PERSONALIZATION_URL.to_string(),
        "home" => CHATGPT_HOME_URL.to_string(),
        raw => dot_accounts::normalize_dot_url(raw)?,
    };
    let url = parse_external_url(&resolved)?;
    let imported_cookies = dot_accounts::load_imported_auth(&id)
        .map(|a| a.cookies)
        .unwrap_or_default();
    if let Some(win) = app.get_webview_window(&popout_label(&id)) {
        if !imported_cookies.is_empty() {
            apply_cookies_to_window(&win, &imported_cookies);
        }
        win.navigate(url)
            .map_err(|err| AppError::Message(format!("独立窗口跳转失败: {err}")))?;
        let _ = win.set_focus();
        return Ok(());
    }
    if let Some(wv) = app.get_webview(&embed_label(&id)) {
        if !imported_cookies.is_empty() {
            apply_cookies_to_webview(&wv, &imported_cookies);
        }
        wv.navigate(url)
            .map_err(|err| AppError::Message(format!("Dot 视图跳转失败: {err}")))?;
        return Ok(());
    }
    Err(AppError::Message(
        "请先打开该 Dot 账号视图再执行跳转".into(),
    ))
}

#[tauri::command]
pub async fn reload_dot_webview(app: AppHandle, id: String) -> AppResult<()> {
    dot_accounts::validate_account_id(&id)?;
    if let Some(win) = app.get_webview_window(&popout_label(&id)) {
        win.reload()
            .map_err(|err| AppError::Message(format!("刷新独立窗口失败: {err}")))?;
        return Ok(());
    }
    if let Some(wv) = app.get_webview(&embed_label(&id)) {
        wv.reload()
            .map_err(|err| AppError::Message(format!("刷新 Dot 视图失败: {err}")))?;
        return Ok(());
    }
    Err(AppError::Message("该 Dot 账号当前处于休眠状态".into()))
}

#[tauri::command]
pub async fn popout_dot_webview(app: AppHandle, id: String) -> AppResult<DotAccountView> {
    let account = dot_accounts::get_account(&id)?;
    let pop_label = popout_label(&id);

    if let Some(existing) = app.get_webview_window(&pop_label) {
        let _ = existing.show();
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return build_account_view(&app, account);
    }

    let current_url = app
        .get_webview(&embed_label(&id))
        .and_then(|wv| wv.url().ok())
        .map(|u| u.to_string())
        .unwrap_or_else(|| account.dot_url.clone());

    close_embedded(&app, &id);

    let profile_dir = dot_accounts::profile_dir_for(&id)?;
    fs::create_dir_all(&profile_dir)
        .map_err(|err| AppError::Message(format!("创建账号隔离目录失败: {err}")))?;
    let target_url = parse_external_url(&current_url)?;
    let imported_auth = dot_accounts::load_imported_auth(&id);
    let has_cookies = imported_auth
        .as_ref()
        .is_some_and(|a| !a.cookies.is_empty());
    let boot_url = if has_cookies {
        parse_external_url("about:blank")?
    } else {
        target_url.clone()
    };

    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(&app, &pop_label, WebviewUrl::External(boot_url))
        .title(format!("Dot · {}", account.name))
        .inner_size(1180.0, 820.0)
        .min_inner_size(760.0, 560.0)
        .user_agent(CLEAN_DESKTOP_UA)
        .background_color(Color(18, 20, 26, 255))
        .disable_drag_drop_handler()
        .on_new_window(|_url, _features| NewWindowResponse::Allow);
    if !has_cookies {
        if let Some(script) = imported_auth
            .as_ref()
            .and_then(dot_accounts::build_at_init_script)
        {
            builder = builder.initialization_script(&script);
        }
    }

    #[cfg(target_os = "macos")]
    {
        builder = builder.data_store_identifier(dot_accounts::data_store_identifier_for(&id));
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.data_directory(profile_dir);
    }

    if !account.proxy_url.is_empty() {
        let proxy = parse_external_url(&account.proxy_url)?;
        builder = builder.proxy_url(proxy);
    }

    let win = builder
        .build()
        .map_err(|err| AppError::Message(format!("弹出独立 Dot 窗口失败: {err}")))?;
    if let Some(auth) = imported_auth.as_ref() {
        if !auth.cookies.is_empty() {
            apply_cookies_to_window(&win, &auth.cookies);
            let _ = win.navigate(target_url);
        }
    }

    let _ = dot_accounts::touch_last_opened(&id);
    let refreshed = dot_accounts::get_account(&id)?;
    build_account_view(&app, refreshed)
}

#[tauri::command]
pub async fn hibernate_dot_webview(app: AppHandle, id: String) -> AppResult<DotAccountView> {
    let account = dot_accounts::get_account(&id)?;
    close_embedded(&app, &id);
    close_popout(&app, &id);
    build_account_view(&app, account)
}

#[tauri::command]
pub fn list_dot_prompt_presets() -> Vec<DotPromptPreset> {
    dot_accounts::builtin_prompt_presets()
}

#[tauri::command]
pub async fn import_dot_account_auth(
    app: AppHandle,
    id: String,
    raw: String,
) -> AppResult<ImportDotAuthResult> {
    let account = dot_accounts::get_account(&id)?;
    let parsed = dot_accounts::parse_imported_auth(&raw)?;
    let auth_kind = parsed.kind().unwrap_or_else(|| "session".into());
    let cookie_count = parsed.cookies.len();
    let has_access_token = parsed.access_token.is_some();
    dot_accounts::save_imported_auth(&id, &parsed)?;

    let target_url = parse_external_url(&account.dot_url)?;
    if has_access_token {
        // Recreate WebView on next activate so initialization_script is registered from boot.
        close_embedded(&app, &id);
        close_popout(&app, &id);
    } else if !parsed.cookies.is_empty() {
        if let Some(win) = app.get_webview_window(&popout_label(&id)) {
            apply_cookies_to_window(&win, &parsed.cookies);
            let _ = win.navigate(target_url);
        } else if let Some(wv) = app.get_webview(&embed_label(&id)) {
            apply_cookies_to_webview(&wv, &parsed.cookies);
            let _ = wv.navigate(target_url);
        }
    }

    let view = build_account_view(&app, account)?;
    Ok(ImportDotAuthResult {
        account: view,
        auth_kind,
        cookie_count,
        has_access_token,
    })
}

#[tauri::command]
pub async fn clear_dot_account_auth(app: AppHandle, id: String) -> AppResult<DotAccountView> {
    let account = dot_accounts::get_account(&id)?;
    dot_accounts::clear_imported_auth(&id)?;
    close_embedded(&app, &id);
    close_popout(&app, &id);
    build_account_view(&app, account)
}

#[tauri::command]
pub async fn import_local_codex_auth(app: AppHandle, id: String) -> AppResult<ImportDotAuthResult> {
    let account = dot_accounts::get_account(&id)?;
    let parsed = dot_accounts::import_local_codex_auth_to_account(&id)?;
    let auth_kind = parsed.kind().unwrap_or_else(|| "access_token".into());
    let cookie_count = parsed.cookies.len();
    let has_access_token = parsed.access_token.is_some();
    close_embedded(&app, &id);
    close_popout(&app, &id);
    let view = build_account_view(&app, account)?;
    Ok(ImportDotAuthResult {
        account: view,
        auth_kind,
        cookie_count,
        has_access_token,
    })
}

#[tauri::command]
pub async fn list_official_dots(id: String) -> AppResult<Vec<OfficialDotInfo>> {
    dot_room::list_account_dots(&id).await
}

#[tauri::command]
pub async fn sync_dot_room(
    id: String,
    room_id: Option<String>,
    limit: Option<usize>,
) -> AppResult<DotRoomSyncSnapshot> {
    dot_room::sync_room(&id, room_id, limit).await
}

#[tauri::command]
pub async fn send_dot_room_message(
    app: AppHandle,
    request: DotRoomSendRequest,
) -> AppResult<Vec<DotRoomMessageView>> {
    dot_room::send_room_message(request, move |ev| {
        let _ = app.emit("dot-room-sync", ev);
    })
    .await
}

#[tauri::command]
pub async fn stop_dot_room_watch(id: String) -> AppResult<()> {
    dot_room::stop_room_watch(&id);
    Ok(())
}

#[tauri::command]
pub async fn list_dot_connectors(id: String) -> AppResult<Vec<DotConnectorView>> {
    dot_room::list_account_connectors(&id).await
}

#[tauri::command]
pub async fn install_dot_mcp_connector(
    request: InstallMcpConnectorRequest,
) -> AppResult<DotConnectorView> {
    dot_room::install_mcp_connector(request).await
}

#[tauri::command]
pub async fn delete_dot_connector_link(
    id: String,
    link_id: String,
    connector_id: Option<String>,
) -> AppResult<()> {
    dot_room::delete_mcp_connector_link(&id, &link_id, connector_id.as_deref()).await
}

#[tauri::command]
pub async fn get_dot_account_instructions(
    id: String,
    dot_id: Option<String>,
) -> AppResult<DotCustomInstructionsView> {
    dot_room::get_account_instructions(&id, dot_id.as_deref()).await
}

#[tauri::command]
pub async fn save_dot_account_instructions(
    id: String,
    dot_id: Option<String>,
    instructions: String,
) -> AppResult<DotCustomInstructionsView> {
    dot_room::save_account_instructions(&id, dot_id.as_deref(), instructions).await
}

#[tauri::command]
pub async fn fetch_dot_room_image(
    id: String,
    room_id: String,
    file_id: String,
    download_url: Option<String>,
    mime_type: Option<String>,
) -> AppResult<String> {
    dot_room::fetch_room_image_data_url(
        &id,
        &room_id,
        &file_id,
        download_url.as_deref(),
        mime_type.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn dispatch_dot_multi_message(
    app: AppHandle,
    request: DotMultiDispatchRequest,
) -> AppResult<Vec<DotDispatchTargetOutcome>> {
    let app_collab = app.clone();
    let app_room = app;
    dot_room::dispatch_multi_dot_message(
        request,
        move |ev| {
            let _ = app_collab.emit("dot-collab-event", ev);
        },
        move |ev| {
            let _ = app_room.emit("dot-room-sync", ev);
        },
    )
    .await
}

#[tauri::command]
pub async fn react_dot_room_message(
    id: String,
    room_id: String,
    message_id: String,
    reaction: Option<String>,
) -> AppResult<()> {
    dot_room::react_room_message(&id, &room_id, &message_id, reaction.as_deref()).await
}

#[tauri::command]
pub async fn list_dot_activity_topics(
    id: String,
    dot_id: Option<String>,
) -> AppResult<Vec<DotActivityTopicView>> {
    dot_room::list_activity_topics(&id, dot_id.as_deref()).await
}

#[tauri::command]
pub async fn get_dot_activity_topic_detail(
    id: String,
    dot_id: Option<String>,
    topic_id: String,
) -> AppResult<DotActivityTopicDetailView> {
    dot_room::get_activity_topic_detail(&id, dot_id.as_deref(), &topic_id).await
}

#[tauri::command]
pub async fn delete_dot_activity_topic(
    id: String,
    dot_id: Option<String>,
    topic_id: String,
) -> AppResult<()> {
    dot_room::delete_activity_topic(&id, dot_id.as_deref(), &topic_id).await
}

#[tauri::command]
pub async fn get_dot_env_status(
    id: String,
    dot_id: Option<String>,
) -> AppResult<DotEnvironmentStatusView> {
    dot_room::get_environment_status(&id, dot_id.as_deref()).await
}

#[tauri::command]
pub async fn control_dot_runtime(
    id: String,
    dot_id: Option<String>,
    action: String,
) -> AppResult<DotEnvironmentStatusView> {
    dot_room::control_dot_runtime(&id, dot_id.as_deref(), &action).await
}

#[tauri::command]
pub async fn list_dot_library_files(
    id: String,
    limit: Option<usize>,
) -> AppResult<Vec<DotLibraryFileView>> {
    dot_room::list_library_files(&id, limit.unwrap_or(50)).await
}

#[tauri::command]
pub async fn download_dot_library_file(
    id: String,
    library_file_id: String,
    file_name: String,
) -> AppResult<String> {
    dot_room::download_library_file(&id, &library_file_id, &file_name).await
}

#[tauri::command]
pub async fn fetch_dot_library_file_bytes(
    id: String,
    library_file_id: String,
) -> AppResult<tauri::ipc::Response> {
    let bytes = dot_room::fetch_library_file_bytes(&id, &library_file_id).await?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn negotiate_dot_cloud_browser_sdp(
    id: String,
    dot_id: Option<String>,
    sdp_offer: String,
) -> AppResult<String> {
    dot_room::negotiate_cloud_browser_sdp(&id, dot_id.as_deref(), &sdp_offer).await
}

#[tauri::command]
pub async fn list_dot_room_messages_before(
    id: String,
    room_id: String,
    before_message_id: String,
    limit: Option<usize>,
) -> AppResult<Vec<DotRoomMessageView>> {
    dot_room::list_room_messages_before(&id, &room_id, &before_message_id, limit.unwrap_or(32))
        .await
}

#[tauri::command]
pub async fn list_dot_automations(
    id: String,
    dot_id: Option<String>,
) -> AppResult<Vec<DotAutomationView>> {
    dot_room::list_automations(&id, dot_id.as_deref()).await
}

#[tauri::command]
pub async fn set_dot_automation_enabled(
    id: String,
    dot_id: Option<String>,
    automation_id: String,
    is_enabled: bool,
) -> AppResult<()> {
    dot_room::set_automation_enabled(&id, dot_id.as_deref(), &automation_id, is_enabled).await
}

#[tauri::command]
pub async fn delete_dot_automation(
    id: String,
    dot_id: Option<String>,
    automation_id: String,
) -> AppResult<()> {
    dot_room::delete_automation(&id, dot_id.as_deref(), &automation_id).await
}

#[tauri::command]
pub async fn save_dot_artifact_to_workspace(
    workspace_path: String,
    relative_path: String,
    account_id: Option<String>,
    library_file_id: Option<String>,
    text_content: Option<String>,
) -> AppResult<String> {
    dot_room::save_artifact_to_workspace(
        &workspace_path,
        &relative_path,
        account_id.as_deref(),
        library_file_id.as_deref(),
        text_content.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn refresh_dot_account_at(app: AppHandle, id: String) -> AppResult<DotAccountView> {
    dot_room::refresh_account_at(&id).await?;
    let account = dot_accounts::get_account(&id)?;
    build_account_view(&app, account)
}

#[tauri::command]
pub async fn peek_dot_accounts_latest() -> AppResult<Vec<DotRoomLatestPeek>> {
    dot_room::peek_all_accounts_latest().await
}

#[tauri::command]
pub async fn list_dot_workspace_files(
    workspace_path: String,
    query: Option<String>,
    limit: Option<usize>,
) -> AppResult<Vec<DotWorkspaceFileEntry>> {
    tauri::async_runtime::spawn_blocking(move || {
        dot_room::list_workspace_files_quick(
            &workspace_path,
            query.as_deref(),
            limit.unwrap_or(200),
        )
    })
    .await
    .map_err(|err| AppError::Message(format!("遍历工作区文件失败: {err}")))?
}

#[tauri::command]
pub async fn read_dot_workspace_file_upload(
    workspace_path: String,
    relative_path: String,
) -> AppResult<DotRoomUploadInput> {
    tauri::async_runtime::spawn_blocking(move || {
        dot_room::read_workspace_file_as_upload(&workspace_path, &relative_path)
    })
    .await
    .map_err(|err| AppError::Message(format!("读取工作区文件失败: {err}")))?
}

#[tauri::command]
pub async fn transcribe_dot_audio(
    id: String,
    audio_base64: String,
    mime_type: Option<String>,
) -> AppResult<String> {
    dot_room::transcribe_audio(&id, &audio_base64, mime_type.as_deref()).await
}

#[tauri::command]
pub async fn capture_dot_desktop_screenshot(
    app: AppHandle,
    hide_window: Option<bool>,
) -> AppResult<DotRoomUploadInput> {
    let should_hide = hide_window.unwrap_or(false);
    if should_hide {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.minimize();
        }
        tokio::time::sleep(std::time::Duration::from_millis(320)).await;
    }
    let res = tauri::async_runtime::spawn_blocking(dot_room::capture_desktop_screenshot_blocking)
        .await
        .map_err(|err| AppError::Message(format!("截屏任务异常: {err}")))?;
    if should_hide {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.set_focus();
        }
    }
    res
}

#[tauri::command]
pub async fn list_dot_workspace_changes(
    workspace_path: String,
) -> AppResult<Vec<DotWorkspaceChangeEntry>> {
    tauri::async_runtime::spawn_blocking(move || {
        dot_room::list_workspace_changes_blocking(&workspace_path)
    })
    .await
    .map_err(|err| AppError::Message(format!("扫描工作区改动失败: {err}")))?
}

#[tauri::command]
pub async fn read_dot_workspace_change_detail(
    workspace_path: String,
    relative_path: String,
) -> AppResult<DotWorkspaceChangeDetail> {
    tauri::async_runtime::spawn_blocking(move || {
        dot_room::read_workspace_change_detail_blocking(&workspace_path, &relative_path)
    })
    .await
    .map_err(|err| AppError::Message(format!("读取工作区文件详情失败: {err}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_oversized_nextauth_session_cookie_for_webview2() {
        let long_val = "a".repeat(4115);
        let cookies = vec![ImportedCookie {
            name: NEXTAUTH_SESSION_COOKIE.to_string(),
            value: long_val.clone(),
            domain: ".chatgpt.com".to_string(),
            path: "/".to_string(),
            secure: true,
            http_only: true,
        }];
        let expanded = expand_cookies_for_webview2(&cookies);
        assert_eq!(expanded.len(), 2);
        assert_eq!(expanded[0].name(), "__Secure-next-auth.session-token.0");
        assert_eq!(expanded[1].name(), "__Secure-next-auth.session-token.1");
        assert!(expanded[0].name().len() + expanded[0].value().len() <= 4096);
        assert!(expanded[1].name().len() + expanded[1].value().len() <= 4096);
        assert_eq!(
            format!("{}{}", expanded[0].value(), expanded[1].value()),
            long_val
        );
        assert_eq!(expanded[0].domain(), Some("chatgpt.com"));
    }
}
