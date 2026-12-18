use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialDotInfo {
    pub id: String,
    pub display_name: String,
    pub messaging_room_id: String,
    pub avatar_url: Option<String>,
    pub status: String,
    pub is_paused: bool,
    pub active_root_thread_id: Option<String>,
    pub owner_account_user_id: Option<String>,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotRoomAttachmentView {
    pub file_id: String,
    pub name: String,
    pub mime_type: String,
    pub size_bytes: Option<u64>,
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotReactionView {
    pub emoji: String,
    pub count: usize,
    pub reacted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotOptionPickerView {
    pub options: Vec<String>,
    pub selected: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotRoomMessageView {
    pub id: String,
    /// "user" | "dot" | "system"
    pub sender: String,
    pub text: String,
    pub attachments: Vec<DotRoomAttachmentView>,
    pub reply_to_id: Option<String>,
    pub reactions: Vec<DotReactionView>,
    pub option_picker: Option<DotOptionPickerView>,
    pub is_option_picker_reply: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotRoomSyncSnapshot {
    pub dot: OfficialDotInfo,
    pub messages: Vec<DotRoomMessageView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotRoomUploadInput {
    pub name: String,
    pub mime_type: String,
    /// Base64 raw payload or `data:<mime>;base64,<payload>`
    pub data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotRoomSendRequest {
    pub account_id: String,
    pub room_id: String,
    pub text: String,
    #[serde(default)]
    pub uploads: Vec<DotRoomUploadInput>,
    #[serde(default)]
    pub reply_to_message_id: Option<String>,
    #[serde(default)]
    pub option_picker_selection: Option<usize>,
    #[serde(default)]
    pub wait_for_reply: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotRoomSyncEvent {
    pub account_id: String,
    pub room_id: String,
    pub kind: String, // "sent" | "update" | "done" | "error"
    pub messages: Vec<DotRoomMessageView>,
    pub waiting: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotConnectorView {
    pub link_id: String,
    pub connector_id: String,
    pub name: String,
    pub description: String,
    pub base_url: Option<String>,
    pub connector_type: String,
    pub auth_type: String,
    pub auth_status: String,
    pub connector_status: String,
    pub actions: Vec<String>,
    pub is_custom_mcp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallMcpConnectorRequest {
    pub account_id: String,
    pub name: String,
    pub description: String,
    pub mcp_url: String,
    /// "none" | "bearer"
    pub auth_mode: String,
    #[serde(default)]
    pub bearer_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotCustomInstructionsView {
    pub dot_id: String,
    pub instructions: String,
    pub revision: u64,
    pub can_edit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotDispatchTarget {
    pub account_id: String,
    pub room_id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotMultiDispatchRequest {
    pub dispatch_id: String,
    pub source_account_id: String,
    pub targets: Vec<DotDispatchTarget>,
    pub text: String,
    #[serde(default)]
    pub uploads: Vec<DotRoomUploadInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotDispatchTargetOutcome {
    pub account_id: String,
    pub name: String,
    pub room_id: String,
    /// "sending" | "waiting" | "done" | "error"
    pub status: String,
    pub reply_text: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotCollabEvent {
    pub dispatch_id: String,
    pub source_account_id: String,
    pub outcome: DotDispatchTargetOutcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotActivityTopicView {
    pub id: String,
    pub title: String,
    pub description: String,
    pub emoji: Option<String>,
    pub status: String,
    pub is_shimmering: bool,
    pub is_scheduled: bool,
    pub scheduled_label: Option<String>,
    pub created_at: String,
    pub last_activity_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotActivityProgressStepView {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: String,
    pub timestamp: String,
    pub is_start: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotActivityTopicDetailView {
    pub topic: DotActivityTopicView,
    pub steps: Vec<DotActivityProgressStepView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotEnvironmentStatusView {
    pub environment_id: Option<String>,
    pub status: String,
    pub remote_desktop_status: Option<String>,
    pub is_paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotLibraryFileView {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub category: String,
    pub size_bytes: Option<u64>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotAutomationView {
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub cadence_label: Option<String>,
    pub next_run_at: Option<String>,
    pub is_enabled: bool,
    pub status: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotRoomLatestPeek {
    pub account_id: String,
    pub account_name: String,
    pub dot_name: String,
    pub room_id: String,
    pub latest_message_id: String,
    pub latest_sender: String,
    pub latest_preview: String,
    pub latest_created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotWorkspaceFileEntry {
    pub relative_path: String,
    pub name: String,
    pub size_bytes: u64,
    pub is_image: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotPeerSummary {
    pub account_id: String,
    pub name: String,
    pub notes: String,
    pub dot_url: String,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotWorkspaceChangeEntry {
    pub relative_path: String,
    pub status: String,
    pub modified_unix: u64,
    pub size_bytes: u64,
    pub is_html: bool,
    pub is_markdown: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotWorkspaceChangeDetail {
    pub relative_path: String,
    pub mime_type: String,
    pub diff_text: Option<String>,
    pub content_text: Option<String>,
    pub size_bytes: u64,
}
