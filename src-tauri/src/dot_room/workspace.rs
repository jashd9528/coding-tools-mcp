use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

use super::models::*;

const SKIP_WORKSPACE_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".coding-tools",
    "__pycache__",
    ".venv",
    ".next",
    ".turbo",
    ".cache",
];

fn guess_mime_from_name(name: &str) -> String {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "md" | "markdown" => "text/markdown",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "css" => "text/css",
        "js" | "mjs" | "cjs" => "text/javascript",
        "ts" | "tsx" | "jsx" | "vue" | "rs" | "py" | "go" | "java" | "c" | "cpp" | "h" | "toml"
        | "yaml" | "yml" | "txt" | "log" | "csv" | "sql" | "sh" | "ps1" => "text/plain",
        _ => "application/octet-stream",
    }
    .to_string()
}

pub fn list_workspace_files_quick(
    workspace_path: &str,
    query: Option<&str>,
    limit: usize,
) -> AppResult<Vec<DotWorkspaceFileEntry>> {
    let root = std::path::PathBuf::from(workspace_path.trim());
    if !root.is_dir() {
        return Err(AppError::Message(format!(
            "工作区目录不存在: {}",
            workspace_path.trim()
        )));
    }
    let q = query.unwrap_or("").trim().to_ascii_lowercase();
    let max_items = limit.clamp(1, 300);
    let mut out = Vec::new();
    let mut stack = vec![(root.clone(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > 6 || out.len() >= max_items {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut subdirs = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if !SKIP_WORKSPACE_DIRS
                    .iter()
                    .any(|skip| skip.eq_ignore_ascii_case(&name))
                {
                    subdirs.push(path);
                }
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let rel = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if !q.is_empty() && !rel.to_ascii_lowercase().contains(&q) {
                continue;
            }
            let mime = guess_mime_from_name(&name);
            out.push(DotWorkspaceFileEntry {
                relative_path: rel,
                name,
                size_bytes: meta.len(),
                is_image: mime.starts_with("image/"),
            });
            if out.len() >= max_items {
                break;
            }
        }
        for sub in subdirs.into_iter().rev() {
            stack.push((sub, depth + 1));
        }
    }
    out.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(out)
}

pub fn read_workspace_file_as_upload(
    workspace_path: &str,
    relative_path: &str,
) -> AppResult<DotRoomUploadInput> {
    let root = std::path::PathBuf::from(workspace_path.trim());
    if !root.is_dir() {
        return Err(AppError::Message("工作区目录不存在".into()));
    }
    let rel_raw = relative_path.trim().replace('\\', "/");
    let rel = std::path::PathBuf::from(&rel_raw);
    for comp in rel.components() {
        if matches!(
            comp,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        ) {
            return Err(AppError::Message("文件路径不能越出工作区目录".into()));
        }
    }
    let full = root.join(&rel);
    let bytes = std::fs::read(&full)
        .map_err(|err| AppError::Message(format!("读取工作区文件失败: {err}")))?;
    if bytes.len() > 15 * 1024 * 1024 {
        return Err(AppError::Message("文件超过 15 MB 上传限制".into()));
    }
    let name = full
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file.txt")
        .to_string();
    let mime_type = guess_mime_from_name(&name);
    Ok(DotRoomUploadInput {
        name,
        mime_type,
        data_base64: BASE64_STD.encode(&bytes),
    })
}

/// Captures a crisp DPI-aware PNG screenshot of the primary Windows desktop display.
pub fn capture_desktop_screenshot_blocking() -> AppResult<DotRoomUploadInput> {
    #[cfg(not(target_os = "windows"))]
    {
        return Err(AppError::Message("本机快捷截屏当前仅支持 Windows".into()));
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        let tmp_png =
            std::env::temp_dir().join(format!("dot-snap-{}.png", Uuid::new_v4().simple()));
        let out_path_str = tmp_png.to_string_lossy().replace('\'', "''");
        let ps_script = [
            "$ErrorActionPreference = 'Stop'",
            "Add-Type -AssemblyName System.Drawing",
            "Add-Type -AssemblyName System.Windows.Forms",
            "$dpiType = @'",
            "using System;",
            "using System.Runtime.InteropServices;",
            "public static class DotDpiHelper {",
            "  [DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();",
            "}",
            "'@",
            "try { Add-Type -TypeDefinition $dpiType -ErrorAction SilentlyContinue; [DotDpiHelper]::SetProcessDPIAware() | Out-Null } catch {}",
            "$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds",
            "$bmp = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)",
            "$g = [System.Drawing.Graphics]::FromImage($bmp)",
            "$g.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)",
            &format!("$bmp.Save('{out_path_str}', [System.Drawing.Imaging.ImageFormat]::Png)"),
            "$g.Dispose(); $bmp.Dispose()",
        ]
        .join("\n");

        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_script])
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|err| AppError::Message(format!("启动截屏失败: {err}")))?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&tmp_png);
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AppError::Message(format!(
                "截屏失败: {}",
                stderr.trim().chars().take(240).collect::<String>()
            )));
        }
        let bytes = std::fs::read(&tmp_png)
            .map_err(|err| AppError::Message(format!("读取截屏图片失败: {err}")))?;
        let _ = std::fs::remove_file(&tmp_png);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Ok(DotRoomUploadInput {
            name: format!("screenshot-{stamp}.png"),
            mime_type: "image/png".into(),
            data_base64: BASE64_STD.encode(&bytes),
        })
    }
}

/// Lists git-modified files plus recently updated files inside a local Coding Tools workspace.
pub fn list_workspace_changes_blocking(
    workspace_path: &str,
) -> AppResult<Vec<DotWorkspaceChangeEntry>> {
    use std::collections::HashMap;
    use std::process::Command;

    let root = std::path::Path::new(workspace_path.trim());
    if !root.is_dir() {
        return Err(AppError::Message(format!(
            "工作区目录不存在: {}",
            root.display()
        )));
    }

    let mut by_rel: HashMap<String, DotWorkspaceChangeEntry> = HashMap::new();

    let mut git_cmd = Command::new("git");
    git_cmd.args([
        "-C",
        &root.to_string_lossy(),
        "status",
        "--porcelain",
        "-uall",
    ]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        git_cmd.creation_flags(0x0800_0000);
    }
    if let Ok(output) = git_cmd.output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                if line.len() < 4 {
                    continue;
                }
                let code = line[..2].trim().to_string();
                let mut rel = line[3..].trim().trim_matches('"').to_string();
                if let Some((_, rhs)) = rel.split_once(" -> ") {
                    rel = rhs.trim().trim_matches('"').to_string();
                }
                let rel_norm = rel.replace('\\', "/");
                let full = root.join(&rel_norm);
                let meta = std::fs::metadata(&full).ok();
                let modified_unix = meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let lower = rel_norm.to_ascii_lowercase();
                by_rel.insert(
                    rel_norm.clone(),
                    DotWorkspaceChangeEntry {
                        relative_path: rel_norm,
                        status: if code.is_empty() { "M".into() } else { code },
                        modified_unix,
                        size_bytes,
                        is_html: lower.ends_with(".html") || lower.ends_with(".htm"),
                        is_markdown: lower.ends_with(".md") || lower.ends_with(".markdown"),
                    },
                );
            }
        }
    }

    const SKIP_DIRS: &[&str] = &[
        ".git",
        "node_modules",
        "target",
        "dist",
        "build",
        ".next",
        ".nuxt",
        ".venv",
        "venv",
        "__pycache__",
        ".idea",
        ".vscode",
    ];
    let mut recent: Vec<DotWorkspaceChangeEntry> = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .max_depth(6)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            if e.file_type().is_dir() {
                let name = e.file_name().to_string_lossy();
                return !SKIP_DIRS.iter().any(|s| s.eq_ignore_ascii_case(&name));
            }
            true
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        let rel_norm = rel.to_string_lossy().replace('\\', "/");
        if by_rel.contains_key(&rel_norm) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified_unix = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let lower = rel_norm.to_ascii_lowercase();
        recent.push(DotWorkspaceChangeEntry {
            relative_path: rel_norm,
            status: "recent".into(),
            modified_unix,
            size_bytes: meta.len(),
            is_html: lower.ends_with(".html") || lower.ends_with(".htm"),
            is_markdown: lower.ends_with(".md") || lower.ends_with(".markdown"),
        });
    }
    recent.sort_by(|a, b| b.modified_unix.cmp(&a.modified_unix));
    let mut merged: Vec<DotWorkspaceChangeEntry> = by_rel.into_values().collect();
    merged.sort_by(|a, b| b.modified_unix.cmp(&a.modified_unix));
    for item in recent.into_iter().take(25) {
        merged.push(item);
    }
    merged.truncate(45);
    Ok(merged)
}

/// Reads git diff (if modified in git) plus UTF-8 file content for live diff / HTML / Markdown review.
pub fn read_workspace_change_detail_blocking(
    workspace_path: &str,
    relative_path: &str,
) -> AppResult<DotWorkspaceChangeDetail> {
    use std::process::Command;

    let root = std::path::Path::new(workspace_path.trim())
        .canonicalize()
        .map_err(|err| AppError::Message(format!("工作区路径无效: {err}")))?;
    let clean_rel = relative_path
        .trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_string();
    if clean_rel.is_empty() || clean_rel.contains("..") {
        return Err(AppError::Message("文件路径不合法".into()));
    }
    let full = root.join(&clean_rel);
    let canonical_file = full
        .canonicalize()
        .map_err(|err| AppError::Message(format!("文件不存在或无法读取: {err}")))?;
    if !canonical_file.starts_with(&root) || !canonical_file.is_file() {
        return Err(AppError::Message("目标文件超出工作区范围".into()));
    }
    let meta = std::fs::metadata(&canonical_file)
        .map_err(|err| AppError::Message(format!("读取文件元信息失败: {err}")))?;
    let size_bytes = meta.len();

    let mime_type = guess_mime_from_name(&clean_rel);
    let mut diff_text: Option<String> = None;
    let mut git_cmd = Command::new("git");
    git_cmd.args([
        "-C",
        &root.to_string_lossy(),
        "diff",
        "--no-color",
        "--",
        &clean_rel,
    ]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        git_cmd.creation_flags(0x0800_0000);
    }
    if let Ok(output) = git_cmd.output() {
        if output.status.success() {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                diff_text = Some(s);
            }
        }
    }

    let content_text = if size_bytes <= 1_500_000 {
        std::fs::read(&canonical_file)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).to_string())
    } else {
        None
    };

    Ok(DotWorkspaceChangeDetail {
        relative_path: clean_rel,
        mime_type,
        diff_text,
        content_text,
        size_bytes,
    })
}
