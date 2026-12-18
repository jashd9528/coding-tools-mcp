use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

use super::client::*;
use super::messages::list_account_dots;
use super::models::*;

pub async fn list_account_connectors(account_id: &str) -> AppResult<Vec<DotConnectorView>> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let res = with_chatgpt_headers(
        client.post(format!(
            "{CHATGPT_BACKEND}/aip/connectors/links/list_accessible"
        )),
        &cred,
    )
    .header("content-type", "application/json")
    .json(&json!({
        "principals": [],
        "link_refresh_strategy": "BLOCKING"
    }))
    .send()
    .await
    .map_err(|err| AppError::Message(format!("获取已安装插件列表失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(
            status,
            &text,
            "获取 ChatGPT 插件列表失败",
        ));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Message(format!("解析插件列表失败: {err}")))?;
    let links = val
        .get("links")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for link in links {
        let link_id = link
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let connector_id = link
            .get("connector_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if connector_id.is_empty() {
            continue;
        }
        let name = link
            .get("connector_name")
            .or_else(|| link.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(&connector_id)
            .to_string();
        let description = link
            .get("connector_description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(240)
            .collect();
        let connector_type = link
            .get("connector_type")
            .and_then(Value::as_str)
            .unwrap_or("MCP")
            .to_string();
        let auth_type = link
            .get("auth_type")
            .and_then(Value::as_str)
            .unwrap_or("NONE")
            .to_string();
        let auth_status = link
            .get("auth_status")
            .and_then(Value::as_str)
            .unwrap_or("ACTIVE")
            .to_string();
        let connector_status = link
            .get("connector_status")
            .and_then(Value::as_str)
            .unwrap_or("ENABLED")
            .to_string();
        let actions = link
            .get("actions")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let is_implicit = link
            .pointer("/labels/implicit_link")
            .and_then(Value::as_str)
            == Some("true")
            || link_id.starts_with("implicit_link::");
        out.push(DotConnectorView {
            link_id,
            connector_id,
            name,
            description,
            base_url: None,
            connector_type,
            auth_type,
            auth_status,
            connector_status,
            actions,
            is_custom_mcp: !is_implicit,
        });
    }
    // Hydrate `base_url` for custom MCP connectors so UI can detect stale tunnel URLs.
    for conn in &mut out {
        if !conn.is_custom_mcp {
            continue;
        }
        let detail_url = format!("{CHATGPT_BACKEND}/aip/connectors/{}", conn.connector_id);
        if let Ok(resp) = with_chatgpt_headers(client.get(detail_url), &cred)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(detail) = resp.json::<Value>().await {
                    conn.base_url = detail
                        .get("base_url")
                        .or_else(|| detail.pointer("/connector/base_url"))
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                }
            }
        }
    }
    // Custom MCP plugins first
    out.sort_by(|a, b| {
        b.is_custom_mcp
            .cmp(&a.is_custom_mcp)
            .then(a.name.cmp(&b.name))
    });
    Ok(out)
}

pub async fn install_mcp_connector(req: InstallMcpConnectorRequest) -> AppResult<DotConnectorView> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(AppError::Message(
            "请填写插件名称，例如 Coding Tools MCP".into(),
        ));
    }
    let mcp_url = req.mcp_url.trim();
    if !mcp_url.starts_with("https://") {
        return Err(AppError::Message(
            "ChatGPT 官方 MCP 插件必须使用公网 https:// 地址（以 /mcp 结尾）".into(),
        ));
    }
    let cred = resolve_cred(&req.account_id)?;
    let client = build_client(&cred.proxy_url, 30)?;

    let use_bearer = req.auth_mode.eq_ignore_ascii_case("bearer")
        || req.auth_mode.eq_ignore_ascii_case("api_key");
    if use_bearer && req.bearer_token.trim().is_empty() {
        return Err(AppError::Message(
            "选择 Bearer 认证时请填写 Bearer Token".into(),
        ));
    }

    let auth_request = if use_bearer {
        json!({
            "supported_auth": [{
                "type": "API_KEY",
                "header_scheme": { "type": "BEARER" }
            }]
        })
    } else {
        json!({
            "supported_auth": [{ "type": "NONE" }]
        })
    };

    let desc = if req.description.trim().is_empty() {
        "Coding Tools MCP local & remote development workspaces"
    } else {
        req.description.trim()
    };
    let norm_target = mcp_url.trim_end_matches('/');

    // Helper to POST /aip/connectors/mcp with OAI-Product-Sku header
    let try_create = |attempt_name: &str| {
        let client = client.clone();
        let cred = cred.clone();
        let attempt_name = attempt_name.to_string();
        let desc = desc.to_string();
        let mcp_url = mcp_url.to_string();
        let auth_request = auth_request.clone();
        async move {
            let res = with_chatgpt_headers(
                client.post(format!("{CHATGPT_BACKEND}/aip/connectors/mcp")),
                &cred,
            )
            .header("oai-product-sku", "CONNECTOR_SETTING")
            .header("content-type", "application/json")
            .json(&json!({
                "name": attempt_name,
                "description": desc,
                "mcp_url": mcp_url,
                "logo_url": Value::Null,
                "auth_request": auth_request,
            }))
            .send()
            .await
            .map_err(|err| AppError::Message(format!("创建官方 MCP 插件失败: {err}")))?;
            let status = res.status().as_u16();
            let text = res.text().await.unwrap_or_default();
            Ok::<(u16, String), AppError>((status, text))
        }
    };

    // Step 1: Create custom MCP connector in ChatGPT account (with automatic 409 name-conflict recovery)
    let (mut c_status, mut c_text) = try_create(name).await?;
    if c_status == 409 {
        if let Ok(existing_list) = list_account_connectors(&req.account_id).await {
            if let Some(same) = existing_list
                .iter()
                .find(|c| c.is_custom_mcp && c.name.eq_ignore_ascii_case(name))
            {
                if same.base_url.as_deref().map(|u| u.trim_end_matches('/')) == Some(norm_target) {
                    // Already synced to this exact tunnel URL; return idempotently.
                    return Ok(same.clone());
                }
                let _ = delete_mcp_connector_link(
                    &req.account_id,
                    &same.link_id,
                    Some(&same.connector_id),
                )
                .await;
                tokio::time::sleep(std::time::Duration::from_millis(450)).await;
                let retry = try_create(name).await?;
                c_status = retry.0;
                c_text = retry.1;
            }
        }
        // If an orphaned unlinked connector still holds the exact name, fall back to a clean suffixed name.
        if c_status == 409 {
            let ts_suffix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() % 100_000)
                .unwrap_or(1);
            let fallback_name = format!("{name} ({ts_suffix})");
            let retry = try_create(&fallback_name).await?;
            c_status = retry.0;
            c_text = retry.1;
        }
    }
    if !(200..300).contains(&c_status) {
        return Err(parse_error_detail(
            c_status,
            &c_text,
            "创建 ChatGPT MCP 插件失败",
        ));
    }
    let created: Value = serde_json::from_str(&c_text).unwrap_or(Value::Null);
    let connector = created.get("connector").unwrap_or(&created);
    let connector_id = connector
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::Message("创建 MCP 插件成功但未返回 connector.id".into()))?
        .to_string();
    let connector_name = connector
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(name)
        .to_string();

    // Step 2: Link / activate the connector immediately
    let install_attempt_id = Uuid::new_v4().to_string();
    let (link_url, link_body) = if use_bearer {
        (
            format!("{CHATGPT_BACKEND}/aip/connectors/links/api_key"),
            json!({
                "connector_id": connector_id,
                "name": connector_name,
                "action_names": [],
                "key": req.bearer_token.trim(),
                "link_params": Value::Null,
                "install_attempt_id": install_attempt_id,
            }),
        )
    } else {
        (
            format!("{CHATGPT_BACKEND}/aip/connectors/links/noauth"),
            json!({
                "connector_id": connector_id,
                "name": connector_name,
                "action_names": [],
                "install_attempt_id": install_attempt_id,
            }),
        )
    };
    let link_res = with_chatgpt_headers(client.post(link_url), &cred)
        .header("oai-product-sku", "CONNECTOR_SETTING")
        .header("content-type", "application/json")
        .json(&link_body)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("连接 MCP 插件失败: {err}")))?;
    let l_status = link_res.status().as_u16();
    let l_text = link_res.text().await.unwrap_or_default();
    if !(200..300).contains(&l_status) {
        return Err(parse_error_detail(
            l_status,
            &l_text,
            "插件已创建但自动连接失败",
        ));
    }
    let linked: Value = serde_json::from_str(&l_text).unwrap_or(Value::Null);
    let link_id = linked
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    Ok(DotConnectorView {
        link_id,
        connector_id,
        name: connector_name,
        description: req.description,
        base_url: Some(mcp_url.to_string()),
        connector_type: "MCP".into(),
        auth_type: if use_bearer {
            "API_KEY".into()
        } else {
            "NONE".into()
        },
        auth_status: "ACTIVE".into(),
        connector_status: "ENABLED".into(),
        actions: Vec::new(),
        is_custom_mcp: true,
    })
}

pub async fn delete_mcp_connector_link(
    account_id: &str,
    link_id: &str,
    connector_id: Option<&str>,
) -> AppResult<()> {
    if link_id.trim().is_empty() {
        return Err(AppError::Message("缺少插件连接 link_id".into()));
    }
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let res = with_chatgpt_headers(
        client.delete(format!(
            "{CHATGPT_BACKEND}/aip/connectors/links/{}",
            link_id.trim()
        )),
        &cred,
    )
    .header("oai-product-sku", "CONNECTOR_SETTING")
    .send()
    .await
    .map_err(|err| AppError::Message(format!("移除插件连接失败: {err}")))?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) && status != 404 {
        let text = res.text().await.unwrap_or_default();
        return Err(parse_error_detail(status, &text, "移除插件连接失败"));
    }
    if let Some(cid) = connector_id.map(str::trim).filter(|s| !s.is_empty()) {
        let del_res = with_chatgpt_headers(
            client.delete(format!("{CHATGPT_BACKEND}/aip/connectors/{cid}")),
            &cred,
        )
        .header("oai-product-sku", "CONNECTOR_SETTING")
        .send()
        .await;
        let deleted_ok = del_res
            .as_ref()
            .is_ok_and(|r| r.status().is_success() || r.status().as_u16() == 404);
        if !deleted_ok {
            // Fallback: rename connector away so the original name can be reused immediately.
            let ts_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let archived = format!("archived-{ts_ms}");
            let _ = with_chatgpt_headers(
                client.patch(format!("{CHATGPT_BACKEND}/aip/connectors/{cid}/name")),
                &cred,
            )
            .header("oai-product-sku", "CONNECTOR_SETTING")
            .header("content-type", "application/json")
            .json(&json!({ "name": archived }))
            .send()
            .await;
            let _ = with_chatgpt_headers(
                client.delete(format!("{CHATGPT_BACKEND}/aip/connectors/{cid}")),
                &cred,
            )
            .header("oai-product-sku", "CONNECTOR_SETTING")
            .send()
            .await;
        }
    }
    Ok(())
}

pub(super) async fn resolve_dot_id_for_account(
    account_id: &str,
    dot_id: Option<&str>,
) -> AppResult<String> {
    if let Some(id) = dot_id.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(id.to_string());
    }
    let dots = list_account_dots(account_id).await?;
    dots.into_iter()
        .next()
        .map(|d| d.id)
        .ok_or_else(|| AppError::Message("该账号尚未创建 Dot，无法读取 Dot 自定义指令。".into()))
}

pub async fn get_account_instructions(
    account_id: &str,
    dot_id: Option<&str>,
) -> AppResult<DotCustomInstructionsView> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let resolved_dot_id = resolve_dot_id_for_account(account_id, dot_id).await?;
    let res = with_chatgpt_headers(
        client
            .get(format!("{CHATGPT_BACKEND}/wham/user-rules"))
            .query(&[
                ("kind", "custom_instructions"),
                ("dotId", resolved_dot_id.as_str()),
            ])
            .header("x-openai-use-sheep", "1"),
        &cred,
    )
    .send()
    .await
    .map_err(|err| AppError::Message(format!("读取 Dot 自定义指令失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "读取 Dot 自定义指令失败"));
    }
    let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok(DotCustomInstructionsView {
        dot_id: val
            .get("dotId")
            .and_then(Value::as_str)
            .unwrap_or(&resolved_dot_id)
            .to_string(),
        instructions: val
            .get("instructions")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        revision: val.get("revision").and_then(Value::as_u64).unwrap_or(0),
        can_edit: val.get("canEdit").and_then(Value::as_bool).unwrap_or(true),
    })
}

pub async fn save_account_instructions(
    account_id: &str,
    dot_id: Option<&str>,
    instructions: String,
) -> AppResult<DotCustomInstructionsView> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let current = get_account_instructions(account_id, dot_id).await?;
    let res = with_chatgpt_headers(
        client
            .put(format!("{CHATGPT_BACKEND}/wham/user-rules"))
            .header("x-openai-use-sheep", "1"),
        &cred,
    )
    .header("content-type", "application/json")
    .json(&json!({
        "kind": "custom_instructions",
        "dotId": current.dot_id,
        "instructions": instructions,
        "expectedRevision": current.revision,
    }))
    .send()
    .await
    .map_err(|err| AppError::Message(format!("保存 Dot 自定义指令失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "写入 Dot 自定义指令失败"));
    }
    let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok(DotCustomInstructionsView {
        dot_id: val
            .get("dotId")
            .and_then(Value::as_str)
            .unwrap_or(&current.dot_id)
            .to_string(),
        instructions: val
            .get("instructions")
            .and_then(Value::as_str)
            .unwrap_or(&instructions)
            .to_string(),
        revision: val
            .get("revision")
            .and_then(Value::as_u64)
            .unwrap_or(current.revision + 1),
        can_edit: val.get("canEdit").and_then(Value::as_bool).unwrap_or(true),
    })
}
