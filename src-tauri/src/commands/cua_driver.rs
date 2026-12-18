use tauri::{AppHandle, Manager, State};

use crate::app_state::AppState;
use crate::cua_driver::{
    self, CuaDriverPolicyConfig, CuaDriverStatusView, CuaPermissionPreset, CuaRunningAppItem,
    CUA_UPSTREAM_SERVER_ID,
};
use crate::error::{AppError, AppResult};
use crate::upstream_mcp::{validate_and_normalize_server, SelfLoopContext, UpstreamSecretPatch};

async fn build_status(app: &AppHandle) -> AppResult<CuaDriverStatusView> {
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let binary = cua_driver::find_cua_driver_binary();
        let version = binary
            .as_deref()
            .and_then(cua_driver::read_cua_driver_version);
        let manifest_path = cua_driver::manifest_yaml_path()?
            .to_string_lossy()
            .to_string();
        let policy = cua_driver::load_policy();
        let state = app_handle.state::<AppState>();
        let overview = state.gateway.upstream.overview(None);
        let upstream = overview
            .servers
            .into_iter()
            .find(|s| s.config.id == CUA_UPSTREAM_SERVER_ID);

        let (
            upstream_registered,
            upstream_enabled,
            upstream_connected,
            upstream_tool_count,
            upstream_last_error,
        ) = match upstream {
            Some(s) => (
                true,
                s.config.enabled,
                s.runtime.status == "connected",
                s.enabled_tool_count,
                s.runtime.last_error,
            ),
            None => (false, false, false, 0, None),
        };

        Ok(CuaDriverStatusView {
            installed: binary.is_some(),
            binary_path: binary.map(|p| p.to_string_lossy().to_string()),
            version,
            manifest_path,
            policy,
            upstream_registered,
            upstream_enabled,
            upstream_connected,
            upstream_tool_count,
            upstream_last_error,
        })
    })
    .await
    .map_err(|err| AppError::Message(format!("查询 Cua Driver 状态失败: {err}")))?
}

#[tauri::command]
pub async fn get_cua_driver_status(app: AppHandle) -> AppResult<CuaDriverStatusView> {
    build_status(&app).await
}

#[tauri::command]
pub async fn install_cua_driver(app: AppHandle) -> AppResult<CuaDriverStatusView> {
    tauri::async_runtime::spawn_blocking(cua_driver::install_cua_driver_blocking)
        .await
        .map_err(|err| AppError::Message(format!("安装任务异常终止: {err}")))??;
    build_status(&app).await
}

#[tauri::command]
pub async fn list_cua_running_apps() -> AppResult<Vec<CuaRunningAppItem>> {
    tauri::async_runtime::spawn_blocking(cua_driver::list_running_desktop_apps_blocking)
        .await
        .map_err(|err| AppError::Message(format!("枚举桌面应用失败: {err}")))?
}

#[tauri::command]
pub async fn apply_cua_driver_policy(
    app: AppHandle,
    state: State<'_, AppState>,
    policy: CuaDriverPolicyConfig,
) -> AppResult<CuaDriverStatusView> {
    if policy.enabled
        && policy.preset == CuaPermissionPreset::BoundedApps
        && policy.allowed_apps.iter().all(|s| s.trim().is_empty())
    {
        return Err(AppError::Message(
            "「白名单应用操控」模式下请至少勾选或添加一个允许操控的应用路径".into(),
        ));
    }

    let app_for_save = app.clone();
    let next_policy = policy.clone();
    tauri::async_runtime::spawn_blocking(move || -> AppResult<()> {
        let binary = cua_driver::find_cua_driver_binary().ok_or_else(|| {
            AppError::Message("本机尚未安装 cua-driver，请先点击「一键安装 Cua Driver」".into())
        })?;
        cua_driver::save_policy(&next_policy)?;
        let manifest_path = cua_driver::write_capability_manifest(&next_policy)?;
        let server_cfg =
            cua_driver::build_upstream_server_config(&binary, &manifest_path, &next_policy);

        app_for_save.state::<AppState>().with_settings(|store| {
            let settings = store.settings();
            if next_policy.enabled && !settings.upstream_mcp.enabled {
                store.set_upstream_global_settings(
                    true,
                    settings.upstream_mcp.always_expose_proxy_tools,
                    Some(settings.upstream_mcp.expose_per_server_proxy_tools),
                    Some(settings.upstream_mcp.direct_tools_warning_threshold),
                )?;
            }
            let refreshed = store.settings();
            let mut next = server_cfg;
            validate_and_normalize_server(
                &mut next,
                &refreshed.upstream_mcp.servers,
                &SelfLoopContext::from_settings(&refreshed),
            )
            .map_err(AppError::Message)?;
            store.save_upstream_server(next, UpstreamSecretPatch::default())?;
            Ok(())
        })
    })
    .await
    .map_err(|err| AppError::Message(format!("应用 Cua Driver 权限策略失败: {err}")))??;

    state
        .gateway
        .upstream
        .disconnect_server(CUA_UPSTREAM_SERVER_ID, true)
        .await;
    state.gateway.upstream.reload_config(None).await;
    if policy.enabled {
        let _ = state
            .gateway
            .upstream
            .test_and_sync_server(CUA_UPSTREAM_SERVER_ID, None)
            .await;
    }
    build_status(&app).await
}

#[tauri::command]
pub async fn emergency_stop_cua_driver(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<CuaDriverStatusView> {
    let app_for_save = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> AppResult<()> {
        cua_driver::revoke_all_sessions_blocking();
        let mut policy = cua_driver::load_policy();
        policy.enabled = false;
        cua_driver::save_policy(&policy)?;
        app_for_save.state::<AppState>().with_settings(|store| {
            let settings = store.settings();
            if let Some(mut srv) = settings
                .upstream_mcp
                .servers
                .into_iter()
                .find(|s| s.id == CUA_UPSTREAM_SERVER_ID)
            {
                srv.enabled = false;
                store.save_upstream_server(srv, UpstreamSecretPatch::default())?;
            }
            Ok(())
        })
    })
    .await
    .map_err(|err| AppError::Message(format!("紧急停止 Cua Driver 失败: {err}")))??;

    state
        .gateway
        .upstream
        .disconnect_server(CUA_UPSTREAM_SERVER_ID, true)
        .await;
    state.gateway.upstream.reload_config(None).await;
    build_status(&app).await
}
