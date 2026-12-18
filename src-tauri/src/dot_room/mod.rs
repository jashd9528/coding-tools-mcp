mod activity;
mod client;
mod collab;
mod connectors;
mod files;
mod messages;
mod models;
mod workspace;

pub use activity::{
    control_dot_runtime, delete_activity_topic, delete_automation, get_activity_topic_detail,
    get_environment_status, list_activity_topics, list_automations, negotiate_cloud_browser_sdp,
    set_automation_enabled,
};
pub use client::refresh_account_at;
pub use collab::{delegate_task_to_peer, dispatch_multi_dot_message, list_peer_summaries};
pub use connectors::{
    delete_mcp_connector_link, get_account_instructions, install_mcp_connector,
    list_account_connectors, save_account_instructions,
};
pub use files::{
    download_library_file, fetch_library_file_bytes, list_library_files, save_artifact_to_workspace,
};
pub use messages::{
    fetch_room_image_data_url, list_account_dots, list_room_messages_before,
    peek_all_accounts_latest, react_room_message, send_room_message, stop_room_watch, sync_room,
    transcribe_audio,
};
pub use models::*;
pub use workspace::{
    capture_desktop_screenshot_blocking, list_workspace_changes_blocking,
    list_workspace_files_quick, read_workspace_change_detail_blocking,
    read_workspace_file_as_upload,
};

#[cfg(test)]
mod tests {
    use super::client::AccountCred;
    use super::messages::parse_room_messages;
    use serde_json::json;

    #[test]
    fn parses_real_dot_room_messages_and_nested_file_attachments() {
        let cred = AccountCred {
            access_token: String::new(),
            account_id: "acct-1".into(),
            user_id: "user-ABC".into(),
            proxy_url: String::new(),
        };
        let sample = json!({
            "items": [
                {
                    "id": "m2",
                    "created_at": "2026-12-16T01:21:00Z",
                    "role": "user",
                    "account_user_id": "calpico-member-deadbeef",
                    "content": { "text": "Dot reply", "attachments": [] },
                    "message_metadata": {
                        "option_picker": { "options": ["先直接搜索 X", "等 MCP 恢复再搜"], "selected": 0 }
                    },
                    "reactions": {
                        "user-ABC__acct-1": "😂",
                        "calpico-member-deadbeef": "👀"
                    }
                },
                {
                    "id": "m1",
                    "created_at": "2026-12-16T01:20:00Z",
                    "role": "user",
                    "account_user_id": "user-ABC__acct-1",
                    "request_id": "req-1",
                    "content": {
                        "text": "看这张图",
                        "attachments": [{
                            "type": "file",
                            "file_id": "CalpicoFile_123",
                            "file": {
                                "id": "CalpicoFile_123",
                                "name": "image.png",
                                "mime_type": "image/png"
                            }
                        }]
                    }
                }
            ]
        });
        let parsed = parse_room_messages(&sample, &cred);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].sender, "user");
        assert_eq!(parsed[0].attachments.len(), 1);
        assert_eq!(parsed[0].attachments[0].name, "image.png");
        assert_eq!(parsed[0].attachments[0].mime_type, "image/png");
        assert_eq!(parsed[1].sender, "dot");
        let picker = parsed[1]
            .option_picker
            .as_ref()
            .expect("option_picker parsed");
        assert_eq!(picker.options, vec!["先直接搜索 X", "等 MCP 恢复再搜"]);
        assert_eq!(picker.selected, Some(0));
        assert_eq!(parsed[1].reactions.len(), 2);
        let laugh = parsed[1]
            .reactions
            .iter()
            .find(|r| r.emoji == "😂")
            .expect("😂 reaction");
        assert_eq!(laugh.count, 1);
        assert!(laugh.reacted);
        let eyes = parsed[1]
            .reactions
            .iter()
            .find(|r| r.emoji == "👀")
            .expect("👀 reaction");
        assert_eq!(eyes.count, 1);
        assert!(!eyes.reacted);
    }
}
