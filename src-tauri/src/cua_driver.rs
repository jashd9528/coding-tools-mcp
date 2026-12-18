use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::platform::platform;
use crate::upstream_mcp::{UpstreamExposeMode, UpstreamServerConfig, UpstreamTransportConfig};
use crate::util::fs::atomic_write_json;

pub const CUA_UPSTREAM_SERVER_ID: &str = "cua-driver-managed";
pub const CUA_UPSTREAM_ALIAS: &str = "cua";

const OBSERVE_TOOLS: &[&str] = &[
    "start_session",
    "end_session",
    "list_apps",
    "list_windows",
    "get_window_state",
    "get_desktop_state",
    "get_screen_size",
    "get_cursor_position",
    "zoom",
    "verify_state",
    "check_permissions",
    "health_report",
];

const BOUNDED_CONTROL_TOOLS: &[&str] = &[
    "start_session",
    "end_session",
    "list_apps",
    "list_windows",
    "get_window_state",
    "get_desktop_state",
    "get_screen_size",
    "get_cursor_position",
    "zoom",
    "verify_state",
    "check_permissions",
    "click",
    "double_click",
    "right_click",
    "drag",
    "scroll",
    "type_text",
    "press_key",
    "hotkey",
    "set_value",
    "invoke_menu",
    "bring_to_front",
    "launch_app",
    "kill_app",
    "run_steps",
    "wait",
];

const PINNED_OBSERVE_TOOLS: &[&str] = &[
    "list_apps",
    "list_windows",
    "get_window_state",
    "get_desktop_state",
    "zoom",
];

const PINNED_CONTROL_TOOLS: &[&str] = &[
    "list_apps",
    "list_windows",
    "get_window_state",
    "get_desktop_state",
    "zoom",
    "run_steps",
    "click",
    "type_text",
    "press_key",
    "hotkey",
    "scroll",
    "bring_to_front",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CuaPermissionPreset {
    #[default]
    ObserveOnly,
    BoundedApps,
    Standard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuaDriverPolicyConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub preset: CuaPermissionPreset,
    #[serde(default)]
    pub allowed_apps: Vec<String>,
    #[serde(default = "default_true")]
    pub allow_desktop_display: bool,
    #[serde(default)]
    pub allow_clipboard_text: bool,
    #[serde(default)]
    pub grant_existing_profile: bool,
    #[serde(default = "default_expires_after")]
    pub expires_after: String,
    #[serde(default = "default_expose_mode")]
    pub expose_mode: String,
}

fn default_true() -> bool {
    true
}

fn default_expires_after() -> String {
    "8h".to_string()
}

fn default_expose_mode() -> String {
    "proxy".to_string()
}

impl Default for CuaDriverPolicyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: CuaPermissionPreset::ObserveOnly,
            allowed_apps: Vec::new(),
            allow_desktop_display: true,
            allow_clipboard_text: false,
            grant_existing_profile: false,
            expires_after: default_expires_after(),
            expose_mode: default_expose_mode(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuaRunningAppItem {
    pub name: String,
    pub executable: String,
    pub title: String,
    pub pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuaDriverStatusView {
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub manifest_path: String,
    pub policy: CuaDriverPolicyConfig,
    pub upstream_registered: bool,
    pub upstream_enabled: bool,
    pub upstream_connected: bool,
    pub upstream_tool_count: usize,
    pub upstream_last_error: Option<String>,
}

fn cua_dir() -> AppResult<PathBuf> {
    let dir = platform().app_config_dir()?.join("cua-driver");
    fs::create_dir_all(&dir)
        .map_err(|err| AppError::Message(format!("创建 Cua Driver 配置目录失败: {err}")))?;
    Ok(dir)
}

pub fn policy_json_path() -> AppResult<PathBuf> {
    Ok(cua_dir()?.join("policy.json"))
}

pub fn manifest_yaml_path() -> AppResult<PathBuf> {
    Ok(cua_dir()?.join("capability-manifest.yaml"))
}

pub fn load_policy() -> CuaDriverPolicyConfig {
    let Ok(path) = policy_json_path() else {
        return CuaDriverPolicyConfig::default();
    };
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<CuaDriverPolicyConfig>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_policy(policy: &CuaDriverPolicyConfig) -> AppResult<()> {
    let path = policy_json_path()?;
    atomic_write_json(&path, policy)?;
    Ok(())
}

pub fn find_cua_driver_binary() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let canonical = PathBuf::from(&local_app_data)
                .join("Programs")
                .join("Cua")
                .join("cua-driver")
                .join("bin")
                .join("cua-driver.exe");
            if canonical.is_file() {
                return Some(canonical);
            }
        }
        if let Some(home) = dirs::home_dir() {
            let fallback = home
                .join(".cua-driver")
                .join("packages")
                .join("current")
                .join("cua-driver.exe");
            if fallback.is_file() {
                return Some(fallback);
            }
        }
    }
    which::which("cua-driver").ok()
}

pub fn read_cua_driver_version(binary: &Path) -> Option<String> {
    let mut cmd = Command::new(binary);
    cmd.arg("--version");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        None
    } else {
        Some(raw)
    }
}

fn yaml_quote(raw: &str) -> String {
    let escaped = raw.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

pub fn render_capability_manifest_yaml(policy: &CuaDriverPolicyConfig) -> String {
    let expires = match policy.expires_after.trim() {
        "2h" | "8h" | "24h" => policy.expires_after.trim(),
        _ => "8h",
    };
    let tools: &[&str] = match policy.preset {
        CuaPermissionPreset::ObserveOnly => OBSERVE_TOOLS,
        CuaPermissionPreset::BoundedApps | CuaPermissionPreset::Standard => BOUNDED_CONTROL_TOOLS,
    };

    let mut lines = vec![
        "version: 3".to_string(),
        format!("expires_after: {expires}"),
        "idle_timeout: 30m".to_string(),
        String::new(),
        "allow:".to_string(),
        "  tools:".to_string(),
    ];
    for t in tools {
        lines.push(format!("    - {t}"));
    }

    lines.push(String::new());
    lines.push("resources:".to_string());

    if policy.preset == CuaPermissionPreset::BoundedApps {
        let clean_apps: Vec<&str> = policy
            .allowed_apps
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if !clean_apps.is_empty() {
            lines.push("  apps:".to_string());
            for app in clean_apps {
                lines.push(format!("    - executable: {}", yaml_quote(app)));
                lines.push("      launch: true".to_string());
                lines.push("      windows: all".to_string());
                lines.push("      terminate: driver_launched".to_string());
            }
        }
    }

    if policy.allow_clipboard_text && policy.preset != CuaPermissionPreset::ObserveOnly {
        lines.push("  clipboard:".to_string());
        lines.push("    system_clipboard:".to_string());
        lines.push("      content_kind: [text]".to_string());
    }

    let display_flag = if policy.preset == CuaPermissionPreset::ObserveOnly {
        true
    } else {
        policy.allow_desktop_display
    };
    lines.push("  desktop:".to_string());
    lines.push(format!(
        "    display: {}",
        if display_flag { "true" } else { "false" }
    ));

    lines.join("\n") + "\n"
}

pub fn write_capability_manifest(policy: &CuaDriverPolicyConfig) -> AppResult<PathBuf> {
    let path = manifest_yaml_path()?;
    let content = render_capability_manifest_yaml(policy);
    fs::write(&path, content)
        .map_err(|err| AppError::Message(format!("写入 Cua Driver 权限清单失败: {err}")))?;
    Ok(path)
}

pub fn build_upstream_server_config(
    binary: &Path,
    manifest_path: &Path,
    policy: &CuaDriverPolicyConfig,
) -> UpstreamServerConfig {
    let mut args = vec!["mcp".to_string()];
    if policy.preset == CuaPermissionPreset::Standard && policy.grant_existing_profile {
        args.push("--grant".to_string());
        args.push("existing-profile".to_string());
    }

    let mut env = BTreeMap::new();
    match policy.preset {
        CuaPermissionPreset::ObserveOnly | CuaPermissionPreset::BoundedApps => {
            env.insert(
                "CUA_DRIVER_PERMISSION_MODE".to_string(),
                "bounded".to_string(),
            );
            env.insert(
                "CUA_DRIVER_CAPABILITY_MANIFEST_FILE".to_string(),
                manifest_path.to_string_lossy().to_string(),
            );
            env.insert(
                "CUA_DRIVER_CAPABILITY_MANIFEST_APPROVED".to_string(),
                "1".to_string(),
            );
        }
        CuaPermissionPreset::Standard => {
            env.insert(
                "CUA_DRIVER_PERMISSION_MODE".to_string(),
                "standard".to_string(),
            );
        }
    }

    let expose_mode = if policy.expose_mode.eq_ignore_ascii_case("direct") {
        UpstreamExposeMode::Direct
    } else {
        UpstreamExposeMode::Proxy
    };

    let pinned_direct_tools: Vec<String> = match policy.preset {
        CuaPermissionPreset::ObserveOnly => PINNED_OBSERVE_TOOLS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        CuaPermissionPreset::BoundedApps | CuaPermissionPreset::Standard => PINNED_CONTROL_TOOLS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    };

    let mode_desc = match policy.preset {
        CuaPermissionPreset::ObserveOnly => "仅查看屏幕与窗口（只读受限模式）",
        CuaPermissionPreset::BoundedApps => "仅限白名单应用操控（受限清单模式）",
        CuaPermissionPreset::Standard => "标准桌面操控模式",
    };

    UpstreamServerConfig {
        id: CUA_UPSTREAM_SERVER_ID.to_string(),
        alias: CUA_UPSTREAM_ALIAS.to_string(),
        name: "Cua Driver (Windows 电脑操作)".to_string(),
        description: format!("通过 Cua Driver 安全执行桌面查看与后台操作 · {mode_desc}"),
        enabled: policy.enabled,
        expose_mode,
        transport: UpstreamTransportConfig::Stdio {
            command: binary.to_string_lossy().to_string(),
            args,
            cwd: None,
            env,
            secret_env_keys: Vec::new(),
        },
        disabled_tools: Vec::new(),
        pinned_direct_tools,
        call_timeout_secs: 90,
        idle_timeout_secs: 600,
        source: "cua_driver_panel".to_string(),
    }
}

pub fn install_cua_driver_blocking() -> AppResult<PathBuf> {
    #[cfg(not(target_os = "windows"))]
    {
        return Err(AppError::Message(
            "一键安装当前仅支持 Windows；macOS/Linux 请运行 curl -fsSL https://cua.ai/driver/install.sh | bash".into(),
        ));
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let ps_cmd = [
            "$ErrorActionPreference = 'Stop'",
            "$env:CUA_DRIVER_NO_CONNECT = '1'",
            "$env:CUA_DRIVER_NO_TEST = '1'",
            "$tmp = Join-Path $env:TEMP ('install-cua-driver-' + [Guid]::NewGuid().ToString('N') + '.ps1')",
            "try {",
            "  $body = Invoke-RestMethod -Uri 'https://cua.ai/driver/install.ps1' -TimeoutSec 60",
            "  Set-Content -LiteralPath $tmp -Value $body -Encoding UTF8",
            "  & powershell -NoProfile -ExecutionPolicy Bypass -File $tmp -NoAutoStart -NoConnect -NoTest",
            "} finally {",
            "  Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue",
            "}",
        ]
        .join("\n");
        let output = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps_cmd,
            ])
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|err| AppError::Message(format!("启动 Cua Driver 安装脚本失败: {err}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let detail = if !stderr.trim().is_empty() {
                stderr.trim()
            } else {
                stdout.trim()
            };
            return Err(AppError::Message(format!(
                "安装 Cua Driver 失败: {}",
                detail.chars().take(360).collect::<String>()
            )));
        }
        find_cua_driver_binary()
            .ok_or_else(|| AppError::Message("安装完成但未在预期路径找到 cua-driver.exe".into()))
    }
}

pub fn list_running_desktop_apps_blocking() -> AppResult<Vec<CuaRunningAppItem>> {
    #[cfg(not(target_os = "windows"))]
    {
        return Ok(Vec::new());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let ps_cmd = [
            "$items = Get-Process | Where-Object { $_.MainWindowTitle -and $_.Path } | Sort-Object ProcessName -Unique | ForEach-Object {",
            "  [PSCustomObject]@{ name = $_.ProcessName; executable = $_.Path; title = $_.MainWindowTitle; pid = $_.Id }",
            "}",
            "if ($items) { $items | ConvertTo-Json -Compress } else { '[]' }",
        ]
        .join("\n");
        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_cmd])
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|err| AppError::Message(format!("获取当前运行应用列表失败: {err}")))?;
        if !output.status.success() {
            return Ok(Vec::new());
        }
        let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if raw.is_empty() || raw == "null" {
            return Ok(Vec::new());
        }
        if raw.starts_with('{') {
            let single: CuaRunningAppItem = serde_json::from_str(&raw)
                .map_err(|e| AppError::Message(format!("解析应用列表失败: {e}")))?;
            return Ok(vec![single]);
        }
        let list: Vec<CuaRunningAppItem> = serde_json::from_str(&raw)
            .map_err(|e| AppError::Message(format!("解析应用列表失败: {e}")))?;
        Ok(list)
    }
}

pub fn revoke_all_sessions_blocking() {
    if let Some(bin) = find_cua_driver_binary() {
        let mut cmd = Command::new(bin);
        cmd.args(["revoke", "--all"]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let _ = cmd.output();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_valid_v3_bounded_manifest_for_observe_and_apps() {
        let observe = CuaDriverPolicyConfig::default();
        let yaml_obs = render_capability_manifest_yaml(&observe);
        assert!(yaml_obs.contains("version: 3"));
        assert!(yaml_obs.contains("list_windows"));
        assert!(!yaml_obs.contains("- click"));
        assert!(yaml_obs.contains("display: true"));

        let bounded = CuaDriverPolicyConfig {
            enabled: true,
            preset: CuaPermissionPreset::BoundedApps,
            allowed_apps: vec![r"C:\Windows\System32\notepad.exe".into()],
            allow_desktop_display: false,
            allow_clipboard_text: true,
            grant_existing_profile: false,
            expires_after: "2h".into(),
            expose_mode: "proxy".into(),
        };
        let yaml_apps = render_capability_manifest_yaml(&bounded);
        assert!(yaml_apps.contains("expires_after: 2h"));
        assert!(yaml_apps.contains("- click"));
        assert!(yaml_apps.contains(r#"executable: "C:\\Windows\\System32\\notepad.exe""#));
        assert!(yaml_apps.contains("content_kind: [text]"));
        assert!(yaml_apps.contains("display: false"));
    }
}
