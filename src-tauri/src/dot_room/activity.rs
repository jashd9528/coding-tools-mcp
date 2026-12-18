use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

use super::client::*;
use super::connectors::resolve_dot_id_for_account;
use super::messages::list_account_dots;
use super::models::*;

pub async fn list_activity_topics(
    account_id: &str,
    dot_id: Option<&str>,
) -> AppResult<Vec<DotActivityTopicView>> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let resolved_dot_id = resolve_dot_id_for_account(account_id, dot_id).await?;
    let url = format!("{CHATGPT_BACKEND}/tbo/{resolved_dot_id}/activity/topics");
    let res = with_chatgpt_headers(client.get(url), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("拉取 Dot 活动列表失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "拉取 Dot 活动列表失败"));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Message(format!("解析 Dot 活动列表失败: {err}")))?;
    let items = val
        .get("data")
        .or_else(|| val.get("items"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let out: Vec<DotActivityTopicView> = items.iter().filter_map(parse_activity_topic).collect();
    Ok(out)
}

fn parse_activity_topic(item: &Value) -> Option<DotActivityTopicView> {
    let id = item
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if id.is_empty() {
        return None;
    }
    let title = item
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("未命名活动")
        .to_string();
    let description = item
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let emoji = item
        .get("emoji")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let status = item
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("complete")
        .to_string();
    let is_shimmering = item
        .get("is_shimmering")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let scheduled_label = item
        .get("scheduled_cadence_label")
        .or_else(|| item.get("scheduled_cadence_detail_label"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let is_scheduled = scheduled_label.is_some()
        || item.get("automation_id").and_then(Value::as_str).is_some()
        || item
            .get("automation_ids")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
    let created_at = item
        .get("created_at")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let last_activity_at = item
        .get("last_activity_at")
        .or_else(|| item.get("last_meaningful_update_time"))
        .and_then(Value::as_str)
        .unwrap_or(&created_at)
        .to_string();
    Some(DotActivityTopicView {
        id,
        title,
        description,
        emoji,
        status,
        is_shimmering,
        is_scheduled,
        scheduled_label,
        created_at,
        last_activity_at,
    })
}

pub async fn get_activity_topic_detail(
    account_id: &str,
    dot_id: Option<&str>,
    topic_id: &str,
) -> AppResult<DotActivityTopicDetailView> {
    let tid = topic_id.trim();
    if tid.is_empty() {
        return Err(AppError::Message("缺少活动 topic_id".into()));
    }
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let resolved_dot_id = resolve_dot_id_for_account(account_id, dot_id).await?;
    let mut url = reqwest::Url::parse(&format!(
        "{CHATGPT_BACKEND}/tbo/{resolved_dot_id}/activity/topics"
    ))
    .map_err(|err| AppError::Message(format!("构造活动详情地址失败: {err}")))?;
    if let Ok(mut segs) = url.path_segments_mut() {
        segs.push(tid).push("items");
    }
    let res = with_chatgpt_headers(client.get(url), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("拉取活动进度详情失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "拉取活动进度详情失败"));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Message(format!("解析活动进度详情失败: {err}")))?;
    let topic = val
        .get("topic")
        .and_then(parse_activity_topic)
        .ok_or_else(|| AppError::Message("活动详情缺少 topic 元数据".into()))?;

    let mut steps: Vec<DotActivityProgressStepView> = Vec::new();
    if let Some(start) = val.get("start") {
        let label = start
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("任务开始")
            .to_string();
        let ts = start
            .get("created_at")
            .and_then(Value::as_str)
            .unwrap_or(&topic.created_at)
            .to_string();
        steps.push(DotActivityProgressStepView {
            id: "start".into(),
            title: if label.eq_ignore_ascii_case("Task started") {
                "任务已开始".into()
            } else {
                label
            },
            description: String::new(),
            status: "complete".into(),
            timestamp: ts,
            is_start: true,
        });
    }

    let mut data_steps: Vec<DotActivityProgressStepView> = val
        .get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let id = item.get("id").and_then(Value::as_str)?.to_string();
                    let title = item
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("进度更新")
                        .to_string();
                    let description = item
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    let status = item
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("complete")
                        .to_string();
                    let timestamp = item
                        .get("completed_at")
                        .or_else(|| item.get("updated_at"))
                        .or_else(|| item.get("created_at"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    Some(DotActivityProgressStepView {
                        id,
                        title,
                        description,
                        status,
                        timestamp,
                        is_start: false,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // Chronological order (oldest -> newest), matching official Progress timeline
    data_steps.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
    steps.extend(data_steps);

    Ok(DotActivityTopicDetailView { topic, steps })
}

pub async fn delete_activity_topic(
    account_id: &str,
    dot_id: Option<&str>,
    topic_id: &str,
) -> AppResult<()> {
    let tid = topic_id.trim();
    if tid.is_empty() {
        return Err(AppError::Message("缺少活动 topic_id".into()));
    }
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let resolved_dot_id = resolve_dot_id_for_account(account_id, dot_id).await?;
    let mut url = reqwest::Url::parse(&format!(
        "{CHATGPT_BACKEND}/tbo/{resolved_dot_id}/activity/topics"
    ))
    .map_err(|err| AppError::Message(format!("构造删除活动地址失败: {err}")))?;
    if let Ok(mut segs) = url.path_segments_mut() {
        segs.push(tid);
    }
    let res = with_chatgpt_headers(client.delete(url), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("删除活动失败: {err}")))?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        let text = res.text().await.unwrap_or_default();
        return Err(parse_error_detail(status, &text, "删除活动失败"));
    }
    Ok(())
}

pub async fn get_environment_status(
    account_id: &str,
    dot_id: Option<&str>,
) -> AppResult<DotEnvironmentStatusView> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let dots = list_account_dots(account_id).await?;
    let dot = match dot_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => dots
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| AppError::Message(format!("未找到 Dot {id}")))?,
        None => dots
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Message("该账号尚未创建 Dot".into()))?,
    };
    let url = format!("{CHATGPT_BACKEND}/tbo/{}/environment/status", dot.id);
    let res = with_chatgpt_headers(client.get(url), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("查询 Dot 环境状态失败: {err}")))?;
    let status_code = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status_code) {
        return Ok(DotEnvironmentStatusView {
            environment_id: None,
            status: if dot.is_paused {
                "paused".into()
            } else {
                dot.status
            },
            remote_desktop_status: None,
            is_paused: dot.is_paused,
        });
    }
    let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let remote_desktop_status =
        val.get("capabilities")
            .and_then(Value::as_array)
            .and_then(|caps| {
                caps.iter()
                    .find(|c| c.get("type").and_then(Value::as_str) == Some("remote_desktop"))
                    .and_then(|c| c.get("status").and_then(Value::as_str))
                    .map(ToString::to_string)
            });
    Ok(DotEnvironmentStatusView {
        environment_id: val
            .get("environmentId")
            .and_then(Value::as_str)
            .map(ToString::to_string),
        status: val
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string(),
        remote_desktop_status,
        is_paused: dot.is_paused,
    })
}

pub async fn control_dot_runtime(
    account_id: &str,
    dot_id: Option<&str>,
    action: &str,
) -> AppResult<DotEnvironmentStatusView> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 30)?;
    let dots = list_account_dots(account_id).await?;
    let dot = match dot_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => dots
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| AppError::Message(format!("未找到 Dot {id}")))?,
        None => dots
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Message("该账号尚未创建 Dot".into()))?,
    };
    let (path, label) = match action {
        "pause" => (
            format!("{CHATGPT_BACKEND}/tbo/{}/runtime/pause", dot.id),
            "暂停 Dot",
        ),
        "resume" => (
            format!("{CHATGPT_BACKEND}/tbo/{}/runtime/resume", dot.id),
            "恢复 Dot",
        ),
        "wake" => (
            format!("{CHATGPT_BACKEND}/tbo/{}/environment/wake", dot.id),
            "唤醒 Dot 环境",
        ),
        "reboot" => (
            format!("{CHATGPT_BACKEND}/tbo/{}/environment/recreate", dot.id),
            "重启 Dot 环境",
        ),
        _ => {
            return Err(AppError::Message(format!(
                "不支持的 Dot 控制动作: {action}"
            )))
        }
    };
    let mut req =
        with_chatgpt_headers(client.post(&path), &cred).header("content-type", "application/json");
    if action == "reboot" {
        if let Some(tid) = dot.active_root_thread_id.as_deref() {
            req = req.query(&[("thread_id", tid)]);
        }
    }
    let res = req
        .json(&json!({}))
        .send()
        .await
        .map_err(|err| AppError::Message(format!("{label}失败: {err}")))?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        let text = res.text().await.unwrap_or_default();
        return Err(parse_error_detail(status, &text, &format!("{label}失败")));
    }
    get_environment_status(account_id, Some(&dot.id)).await
}

pub async fn negotiate_cloud_browser_sdp(
    account_id: &str,
    dot_id: Option<&str>,
    sdp_offer: &str,
) -> AppResult<String> {
    if sdp_offer.trim().is_empty() {
        return Err(AppError::Message("缺少 WebRTC SDP Offer".into()));
    }
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 30)?;
    let dots = list_account_dots(account_id).await?;
    let dot = match dot_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => dots
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| AppError::Message(format!("未找到 Dot {id}")))?,
        None => dots
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Message("该账号尚未创建 Dot".into()))?,
    };
    let thread_id = dot
        .active_root_thread_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::Message("该 Dot 尚未初始化云端线程，请先发送一条对话消息".into())
        })?;

    // Best-effort wake if environment is offline
    if let Ok(env) = get_environment_status(account_id, Some(&dot.id)).await {
        if env.status.eq_ignore_ascii_case("offline") {
            let _ = control_dot_runtime(account_id, Some(&dot.id), "wake").await;
        }
    }

    let mut url = reqwest::Url::parse("https://realtime.chatgpt.com/v1/cua")
        .map_err(|err| AppError::Message(format!("构造云端浏览器地址失败: {err}")))?;
    url.query_pairs_mut()
        .append_pair("source", "aeon")
        .append_pair("thread_id", thread_id)
        .append_pair("aeon_id", &dot.id);

    let res = with_chatgpt_headers(client.post(url), &cred)
        .header("content-type", "application/sdp")
        .body(sdp_offer.to_string())
        .send()
        .await
        .map_err(|err| AppError::Message(format!("连接 Dot 云端浏览器失败: {err}")))?;
    let status = res.status().as_u16();
    let answer = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(
            status,
            &answer,
            "连接 Dot 云端浏览器失败",
        ));
    }
    if !answer.contains("v=0") {
        return Err(AppError::Message(
            "云端浏览器返回了无效的 WebRTC SDP 应答".into(),
        ));
    }
    Ok(answer)
}

pub async fn list_automations(
    account_id: &str,
    dot_id: Option<&str>,
) -> AppResult<Vec<DotAutomationView>> {
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let resolved_dot_id = resolve_dot_id_for_account(account_id, dot_id).await?;
    let url = format!("{CHATGPT_BACKEND}/tbo/{resolved_dot_id}/automations?limit=100");
    let res = with_chatgpt_headers(client.get(url), &cred)
        .send()
        .await
        .map_err(|err| AppError::Message(format!("拉取 Dot 定时任务失败: {err}")))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_error_detail(status, &text, "拉取 Dot 定时任务失败"));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Message(format!("解析 Dot 定时任务失败: {err}")))?;
    let items = val
        .get("items")
        .or_else(|| val.get("data"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for item in items {
        let id = item
            .get("id")
            .or_else(|| item.get("jawbone_id"))
            .or_else(|| item.get("automation_id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if id.is_empty() {
            continue;
        }
        let title = item
            .get("title")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("未命名定时任务")
            .to_string();
        let prompt = item
            .get("prompt")
            .or_else(|| item.get("description"))
            .or_else(|| item.get("instructions"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let cadence_label = item
            .get("cadence_label")
            .or_else(|| item.get("scheduled_cadence_label"))
            .or_else(|| item.get("schedule_description"))
            .or_else(|| item.get("rrule"))
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let next_run_at = item
            .get("next_run_at")
            .or_else(|| item.get("scheduled_next_run_at"))
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let status_str = item
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("enabled")
            .to_string();
        let is_enabled = item
            .get("is_enabled")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| {
                !status_str.eq_ignore_ascii_case("paused")
                    && !status_str.eq_ignore_ascii_case("disabled")
            });
        let updated_at = item
            .get("updated_at")
            .or_else(|| item.get("created_at"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        out.push(DotAutomationView {
            id,
            title,
            prompt,
            cadence_label,
            next_run_at,
            is_enabled,
            status: status_str,
            updated_at,
        });
    }
    Ok(out)
}

pub async fn set_automation_enabled(
    account_id: &str,
    dot_id: Option<&str>,
    automation_id: &str,
    is_enabled: bool,
) -> AppResult<()> {
    let aid = automation_id.trim();
    if aid.is_empty() {
        return Err(AppError::Message("缺少定时任务 ID".into()));
    }
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let resolved_dot_id = resolve_dot_id_for_account(account_id, dot_id).await?;
    let url = format!("{CHATGPT_BACKEND}/tbo/{resolved_dot_id}/automations/set_status");
    let res = with_chatgpt_headers(client.post(url), &cred)
        .header("content-type", "application/json")
        .json(&json!({ "jawbone_id": aid, "is_enabled": is_enabled }))
        .send()
        .await
        .map_err(|err| AppError::Message(format!("更新定时任务状态失败: {err}")))?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        let text = res.text().await.unwrap_or_default();
        return Err(parse_error_detail(status, &text, "更新定时任务状态失败"));
    }
    Ok(())
}

pub async fn delete_automation(
    account_id: &str,
    dot_id: Option<&str>,
    automation_id: &str,
) -> AppResult<()> {
    let aid = automation_id.trim();
    if aid.is_empty() {
        return Err(AppError::Message("缺少定时任务 ID".into()));
    }
    let cred = resolve_cred(account_id)?;
    let client = build_client(&cred.proxy_url, 25)?;
    let resolved_dot_id = resolve_dot_id_for_account(account_id, dot_id).await?;
    let url = format!("{CHATGPT_BACKEND}/tbo/{resolved_dot_id}/automations/remove");
    let res = with_chatgpt_headers(client.post(url), &cred)
        .header("content-type", "application/json")
        .json(&json!({ "automation_id": aid }))
        .send()
        .await
        .map_err(|err| AppError::Message(format!("删除定时任务失败: {err}")))?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        let text = res.text().await.unwrap_or_default();
        return Err(parse_error_detail(status, &text, "删除定时任务失败"));
    }
    Ok(())
}
