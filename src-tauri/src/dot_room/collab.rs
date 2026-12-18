use std::sync::Arc;

use crate::dot_accounts;
use crate::error::{AppError, AppResult};

use super::messages::{list_account_dots, send_room_message, sync_room};
use super::models::*;

pub fn list_peer_summaries() -> AppResult<Vec<DotPeerSummary>> {
    let accounts = dot_accounts::list_accounts()?;
    Ok(accounts
        .into_iter()
        .map(|acc| {
            let ready = dot_accounts::load_imported_auth(&acc.id)
                .and_then(|a| a.access_token)
                .is_some_and(|t| !t.trim().is_empty());
            DotPeerSummary {
                account_id: acc.id,
                name: acc.name,
                notes: acc.notes,
                dot_url: acc.dot_url,
                ready,
            }
        })
        .collect())
}

fn extract_latest_dot_reply(
    before_ids: &std::collections::HashSet<String>,
    after: &[DotRoomMessageView],
) -> String {
    let fresh: Vec<&str> = after
        .iter()
        .filter(|m| m.sender == "dot" && !before_ids.contains(&m.id))
        .map(|m| m.text.trim())
        .filter(|t| !t.is_empty())
        .collect();
    if !fresh.is_empty() {
        return fresh.join("\n\n");
    }
    after
        .iter()
        .rev()
        .find(|m| m.sender == "dot" && !m.text.trim().is_empty())
        .map(|m| m.text.trim().to_string())
        .unwrap_or_default()
}

pub async fn dispatch_multi_dot_message<FC, FR>(
    req: DotMultiDispatchRequest,
    emit_collab: FC,
    emit_room: FR,
) -> AppResult<Vec<DotDispatchTargetOutcome>>
where
    FC: Fn(DotCollabEvent) + Send + Sync + 'static,
    FR: Fn(DotRoomSyncEvent) + Send + Sync + 'static,
{
    if req.targets.is_empty() {
        return Err(AppError::Message("请至少选择一个目标 Dot 账号".into()));
    }
    let emit_collab = Arc::new(emit_collab);
    let emit_room = Arc::new(emit_room);
    let mut handles = Vec::with_capacity(req.targets.len());

    for target in req.targets {
        let dispatch_id = req.dispatch_id.clone();
        let source_account_id = req.source_account_id.clone();
        let text = req.text.clone();
        let uploads = req.uploads.clone();
        let ec = Arc::clone(&emit_collab);
        let er = Arc::clone(&emit_room);

        handles.push(tokio::spawn(async move {
            let acc_id = target.account_id.clone();
            let name = target.name.clone();
            ec(DotCollabEvent {
                dispatch_id: dispatch_id.clone(),
                source_account_id: source_account_id.clone(),
                outcome: DotDispatchTargetOutcome {
                    account_id: acc_id.clone(),
                    name: name.clone(),
                    room_id: target.room_id.clone().unwrap_or_default(),
                    status: "sending".into(),
                    reply_text: String::new(),
                    error: None,
                },
            });

            let room_id = match target.room_id.filter(|s| !s.trim().is_empty()) {
                Some(rid) => rid,
                None => match list_account_dots(&acc_id).await {
                    Ok(list) => match list.into_iter().next() {
                        Some(dot) => dot.messaging_room_id,
                        None => {
                            let outcome = DotDispatchTargetOutcome {
                                account_id: acc_id,
                                name,
                                room_id: String::new(),
                                status: "error".into(),
                                reply_text: String::new(),
                                error: Some("该账号尚未创建官方 Dot 房间".into()),
                            };
                            ec(DotCollabEvent {
                                dispatch_id,
                                source_account_id,
                                outcome: outcome.clone(),
                            });
                            return outcome;
                        }
                    },
                    Err(err) => {
                        let outcome = DotDispatchTargetOutcome {
                            account_id: acc_id,
                            name,
                            room_id: String::new(),
                            status: "error".into(),
                            reply_text: String::new(),
                            error: Some(err.to_string()),
                        };
                        ec(DotCollabEvent {
                            dispatch_id,
                            source_account_id,
                            outcome: outcome.clone(),
                        });
                        return outcome;
                    }
                },
            };

            let before_ids: std::collections::HashSet<String> =
                sync_room(&acc_id, Some(room_id.clone()), Some(32))
                    .await
                    .map(|snap| snap.messages.into_iter().map(|m| m.id).collect())
                    .unwrap_or_default();

            let send_req = DotRoomSendRequest {
                account_id: acc_id.clone(),
                room_id: room_id.clone(),
                text,
                uploads,
                reply_to_message_id: None,
                option_picker_selection: None,
                wait_for_reply: true,
            };

            let ec_inner = Arc::clone(&ec);
            let er_inner = Arc::clone(&er);
            let dispatch_inner = dispatch_id.clone();
            let source_inner = source_account_id.clone();
            let acc_inner = acc_id.clone();
            let name_inner = name.clone();
            let room_inner = room_id.clone();
            let before_for_cb = before_ids.clone();

            match send_room_message(send_req, move |ev| {
                if acc_inner == source_inner {
                    er_inner(ev.clone());
                }
                let reply_text = extract_latest_dot_reply(&before_for_cb, &ev.messages);
                let status = if ev.waiting { "waiting" } else { "done" };
                ec_inner(DotCollabEvent {
                    dispatch_id: dispatch_inner.clone(),
                    source_account_id: source_inner.clone(),
                    outcome: DotDispatchTargetOutcome {
                        account_id: acc_inner.clone(),
                        name: name_inner.clone(),
                        room_id: room_inner.clone(),
                        status: status.into(),
                        reply_text,
                        error: ev.error,
                    },
                });
            })
            .await
            {
                Ok(final_msgs) => {
                    let reply_text = extract_latest_dot_reply(&before_ids, &final_msgs);
                    let outcome = DotDispatchTargetOutcome {
                        account_id: acc_id,
                        name,
                        room_id,
                        status: "done".into(),
                        reply_text,
                        error: None,
                    };
                    ec(DotCollabEvent {
                        dispatch_id,
                        source_account_id,
                        outcome: outcome.clone(),
                    });
                    outcome
                }
                Err(err) => {
                    let outcome = DotDispatchTargetOutcome {
                        account_id: acc_id,
                        name,
                        room_id,
                        status: "error".into(),
                        reply_text: String::new(),
                        error: Some(err.to_string()),
                    };
                    ec(DotCollabEvent {
                        dispatch_id,
                        source_account_id,
                        outcome: outcome.clone(),
                    });
                    outcome
                }
            }
        }));
    }

    let mut outcomes = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(o) = h.await {
            outcomes.push(o);
        }
    }
    Ok(outcomes)
}

/// Used by built-in MCP tool `dot_delegate_task` so one Dot can autonomously assign
/// a subtask to another configured Dot account and receive its official room reply.
pub async fn delegate_task_to_peer(
    target_query: &str,
    task: &str,
    wait_for_reply: bool,
) -> AppResult<DotDispatchTargetOutcome> {
    let query = target_query.trim();
    if query.is_empty() {
        return Err(AppError::Message(
            "target 不能为空，请填写目标 Dot 账号名或 ID".into(),
        ));
    }
    let task_text = task.trim();
    if task_text.is_empty() {
        return Err(AppError::Message("task 不能为空".into()));
    }
    let peers = list_peer_summaries()?;
    let q_lower = query.to_ascii_lowercase();
    let matched = peers
        .iter()
        .find(|p| p.account_id == query || p.name.eq_ignore_ascii_case(query))
        .or_else(|| {
            peers
                .iter()
                .find(|p| p.name.to_ascii_lowercase().contains(&q_lower))
        })
        .cloned()
        .ok_or_else(|| {
            let names = peers
                .iter()
                .map(|p| format!("{} ({})", p.name, p.account_id))
                .collect::<Vec<_>>()
                .join(", ");
            AppError::Message(format!("未找到目标 Dot 账号「{query}」。可用账号：{names}"))
        })?;
    if !matched.ready {
        return Err(AppError::Message(format!(
            "目标 Dot 账号「{}」尚未导入 AT，无法委派任务。",
            matched.name
        )));
    }
    let dots = list_account_dots(&matched.account_id).await?;
    let dot = dots.into_iter().next().ok_or_else(|| {
        AppError::Message(format!("目标账号「{}」尚未初始化官方 Dot。", matched.name))
    })?;
    let before_ids: std::collections::HashSet<String> = sync_room(
        &matched.account_id,
        Some(dot.messaging_room_id.clone()),
        Some(32),
    )
    .await
    .map(|snap| snap.messages.into_iter().map(|m| m.id).collect())
    .unwrap_or_default();
    let final_msgs = send_room_message(
        DotRoomSendRequest {
            account_id: matched.account_id.clone(),
            room_id: dot.messaging_room_id.clone(),
            text: task_text.to_string(),
            uploads: Vec::new(),
            reply_to_message_id: None,
            option_picker_selection: None,
            wait_for_reply,
        },
        |_| {},
    )
    .await?;
    let reply_text = if wait_for_reply {
        extract_latest_dot_reply(&before_ids, &final_msgs)
    } else {
        "任务已派发到目标 Dot 房间（未等待回复）。".into()
    };
    Ok(DotDispatchTargetOutcome {
        account_id: matched.account_id,
        name: matched.name,
        room_id: dot.messaging_room_id,
        status: "done".into(),
        reply_text,
        error: None,
    })
}
