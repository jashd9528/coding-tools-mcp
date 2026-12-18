import { invoke } from "@tauri-apps/api/core";

export type DotRuntimeStatus = "active" | "background" | "popout" | "hibernated";

export interface DotAccountView {
  id: string;
  name: string;
  dotUrl: string;
  notes: string;
  proxyUrl: string;
  createdAt: number;
  updatedAt: number;
  lastOpenedAt: number | null;
  profileDir: string;
  status: DotRuntimeStatus;
  currentUrl: string | null;
  authKind: "session" | "access_token" | "session+at" | null;
  authExpiresAt: number | null;
}

export interface ImportDotAuthResult {
  account: DotAccountView;
  authKind: string;
  cookieCount: number;
  hasAccessToken: boolean;
}

export interface DotAccountInput {
  name: string;
  dotUrl: string;
  notes: string;
  proxyUrl: string;
}

export interface DotWebviewBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DotPromptPreset {
  id: string;
  title: string;
  badge: string;
  summary: string;
  prompt: string;
}

export interface OfficialDotInfo {
  id: string;
  displayName: string;
  messagingRoomId: string;
  avatarUrl: string | null;
  status: string;
  isPaused: boolean;
  activeRootThreadId: string | null;
  ownerAccountUserId: string | null;
  preview: string | null;
}

export interface DotReactionView {
  emoji: string;
  count: number;
  reacted: boolean;
}

export interface DotOptionPickerView {
  options: string[];
  selected: number | null;
}

export interface DotRoomAttachmentView {
  fileId: string;
  name: string;
  mimeType: string;
  sizeBytes: number | null;
  downloadUrl: string | null;
}

export interface DotRoomMessageView {
  id: string;
  sender: "user" | "dot" | "system";
  text: string;
  attachments: DotRoomAttachmentView[];
  replyToId: string | null;
  reactions: DotReactionView[];
  optionPicker: DotOptionPickerView | null;
  isOptionPickerReply: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface DotRoomSyncSnapshot {
  dot: OfficialDotInfo;
  messages: DotRoomMessageView[];
}

export interface DotRoomUploadInput {
  name: string;
  mimeType: string;
  dataBase64: string;
}

export interface DotRoomSendRequest {
  accountId: string;
  roomId: string;
  text: string;
  uploads: DotRoomUploadInput[];
  replyToMessageId?: string | null;
  optionPickerSelection?: number | null;
  waitForReply: boolean;
}

export interface DotRoomSyncEvent {
  accountId: string;
  roomId: string;
  kind: "sent" | "update" | "done" | "error";
  messages: DotRoomMessageView[];
  waiting: boolean;
  error: string | null;
}

export interface DotConnectorView {
  linkId: string;
  connectorId: string;
  name: string;
  description: string;
  baseUrl: string | null;
  connectorType: string;
  authType: string;
  authStatus: string;
  connectorStatus: string;
  actions: string[];
  isCustomMcp: boolean;
}

export interface InstallMcpConnectorRequest {
  accountId: string;
  name: string;
  description: string;
  mcpUrl: string;
  authMode: "none" | "bearer";
  bearerToken: string;
}

export interface DotCustomInstructionsView {
  dotId: string;
  instructions: string;
  revision: number;
  canEdit: boolean;
}

export interface DotDispatchTarget {
  accountId: string;
  roomId: string | null;
  name: string;
}

export interface DotMultiDispatchRequest {
  dispatchId: string;
  sourceAccountId: string;
  targets: DotDispatchTarget[];
  text: string;
  uploads: DotRoomUploadInput[];
}

export interface DotDispatchTargetOutcome {
  accountId: string;
  name: string;
  roomId: string;
  status: "sending" | "waiting" | "done" | "error";
  replyText: string;
  error: string | null;
}

export interface DotCollabEvent {
  dispatchId: string;
  sourceAccountId: string;
  outcome: DotDispatchTargetOutcome;
}

export interface DotActivityTopicView {
  id: string;
  title: string;
  description: string;
  emoji: string | null;
  status: string;
  isShimmering: boolean;
  isScheduled: boolean;
  scheduledLabel: string | null;
  createdAt: string;
  lastActivityAt: string;
}

export interface DotActivityProgressStepView {
  id: string;
  title: string;
  description: string;
  status: string;
  timestamp: string;
  isStart: boolean;
}

export interface DotActivityTopicDetailView {
  topic: DotActivityTopicView;
  steps: DotActivityProgressStepView[];
}

export interface DotEnvironmentStatusView {
  environmentId: string | null;
  status: string;
  remoteDesktopStatus: string | null;
  isPaused: boolean;
}

export interface DotLibraryFileView {
  id: string;
  name: string;
  mimeType: string;
  category: string;
  sizeBytes: number | null;
  updatedAt: string;
}

export interface DotAutomationView {
  id: string;
  title: string;
  prompt: string;
  cadenceLabel: string | null;
  nextRunAt: string | null;
  isEnabled: boolean;
  status: string;
  updatedAt: string;
}

export interface DotRoomLatestPeek {
  accountId: string;
  accountName: string;
  dotName: string;
  roomId: string;
  latestMessageId: string;
  latestSender: string;
  latestPreview: string;
  latestCreatedAt: string;
}

export interface DotWorkspaceFileEntry {
  relativePath: string;
  name: string;
  sizeBytes: number;
  isImage: boolean;
}

export interface DotWorkspaceChangeEntry {
  relativePath: string;
  status: string;
  modifiedUnix: number;
  sizeBytes: number;
  isHtml: boolean;
  isMarkdown: boolean;
}

export interface DotWorkspaceChangeDetail {
  relativePath: string;
  mimeType: string;
  diffText: string | null;
  contentText: string | null;
  sizeBytes: number;
}

export const listDotAccounts = () => invoke<DotAccountView[]>("list_dot_accounts");
export const createDotAccount = (input: DotAccountInput) =>
  invoke<DotAccountView>("create_dot_account", { input });
export const updateDotAccount = (id: string, input: DotAccountInput) =>
  invoke<DotAccountView>("update_dot_account", { id, input });
export const deleteDotAccount = (id: string, removeProfileData: boolean) =>
  invoke<void>("delete_dot_account", { id, removeProfileData });
export const activateDotWebview = (id: string, bounds: DotWebviewBounds) =>
  invoke<DotAccountView>("activate_dot_webview", { id, bounds });
export const resizeDotWebview = (id: string, bounds: DotWebviewBounds) =>
  invoke<void>("resize_dot_webview", { id, bounds });
export const hideAllDotWebviews = () => invoke<void>("hide_all_dot_webviews");
export const navigateDotWebview = (id: string, target: string) =>
  invoke<void>("navigate_dot_webview", { id, target });
export const reloadDotWebview = (id: string) => invoke<void>("reload_dot_webview", { id });
export const popoutDotWebview = (id: string) =>
  invoke<DotAccountView>("popout_dot_webview", { id });
export const hibernateDotWebview = (id: string) =>
  invoke<DotAccountView>("hibernate_dot_webview", { id });
export const listDotPromptPresets = () =>
  invoke<DotPromptPreset[]>("list_dot_prompt_presets");
export const importDotAccountAuth = (id: string, raw: string) =>
  invoke<ImportDotAuthResult>("import_dot_account_auth", { id, raw });
export const clearDotAccountAuth = (id: string) =>
  invoke<DotAccountView>("clear_dot_account_auth", { id });
export const importLocalCodexAuth = (id: string) =>
  invoke<ImportDotAuthResult>("import_local_codex_auth", { id });
export const listOfficialDots = (id: string) =>
  invoke<OfficialDotInfo[]>("list_official_dots", { id });
export const syncDotRoom = (id: string, roomId: string | null = null, limit = 32) =>
  invoke<DotRoomSyncSnapshot>("sync_dot_room", { id, roomId, limit });
export const sendDotRoomMessage = (request: DotRoomSendRequest) =>
  invoke<DotRoomMessageView[]>("send_dot_room_message", { request });
export const stopDotRoomWatch = (id: string) =>
  invoke<void>("stop_dot_room_watch", { id });
export const listDotConnectors = (id: string) =>
  invoke<DotConnectorView[]>("list_dot_connectors", { id });
export const installDotMcpConnector = (request: InstallMcpConnectorRequest) =>
  invoke<DotConnectorView>("install_dot_mcp_connector", { request });
export const deleteDotConnectorLink = (
  id: string,
  linkId: string,
  connectorId: string | null = null,
) => invoke<void>("delete_dot_connector_link", { id, linkId, connectorId });
export const getDotAccountInstructions = (id: string, dotId: string | null = null) =>
  invoke<DotCustomInstructionsView>("get_dot_account_instructions", { id, dotId });
export const saveDotAccountInstructions = (
  id: string,
  dotId: string | null,
  instructions: string,
) =>
  invoke<DotCustomInstructionsView>("save_dot_account_instructions", {
    id,
    dotId,
    instructions,
  });
export const fetchDotRoomImage = (
  id: string,
  roomId: string,
  fileId: string,
  downloadUrl: string | null = null,
  mimeType: string | null = null,
) =>
  invoke<string>("fetch_dot_room_image", {
    id,
    roomId,
    fileId,
    downloadUrl,
    mimeType,
  });
export const dispatchDotMultiMessage = (request: DotMultiDispatchRequest) =>
  invoke<DotDispatchTargetOutcome[]>("dispatch_dot_multi_message", { request });
export const reactDotRoomMessage = (
  id: string,
  roomId: string,
  messageId: string,
  reaction: string | null,
) => invoke<void>("react_dot_room_message", { id, roomId, messageId, reaction });
export const listDotActivityTopics = (id: string, dotId: string | null = null) =>
  invoke<DotActivityTopicView[]>("list_dot_activity_topics", { id, dotId });
export const getDotActivityTopicDetail = (
  id: string,
  dotId: string | null,
  topicId: string,
) => invoke<DotActivityTopicDetailView>("get_dot_activity_topic_detail", { id, dotId, topicId });
export const deleteDotActivityTopic = (
  id: string,
  dotId: string | null,
  topicId: string,
) => invoke<void>("delete_dot_activity_topic", { id, dotId, topicId });
export const getDotEnvStatus = (id: string, dotId: string | null = null) =>
  invoke<DotEnvironmentStatusView>("get_dot_env_status", { id, dotId });
export const controlDotRuntime = (
  id: string,
  dotId: string | null,
  action: "pause" | "resume" | "wake" | "reboot",
) => invoke<DotEnvironmentStatusView>("control_dot_runtime", { id, dotId, action });
export const listDotLibraryFiles = (id: string, limit = 50) =>
  invoke<DotLibraryFileView[]>("list_dot_library_files", { id, limit });
export const downloadDotLibraryFile = (
  id: string,
  libraryFileId: string,
  fileName: string,
) => invoke<string>("download_dot_library_file", { id, libraryFileId, fileName });
export const fetchDotLibraryFileBytes = (id: string, libraryFileId: string) =>
  invoke<ArrayBuffer>("fetch_dot_library_file_bytes", { id, libraryFileId });
export const negotiateDotCloudBrowserSdp = (
  id: string,
  dotId: string | null,
  sdpOffer: string,
) => invoke<string>("negotiate_dot_cloud_browser_sdp", { id, dotId, sdpOffer });
export const listDotRoomMessagesBefore = (
  id: string,
  roomId: string,
  beforeMessageId: string,
  limit = 32,
) =>
  invoke<DotRoomMessageView[]>("list_dot_room_messages_before", {
    id,
    roomId,
    beforeMessageId,
    limit,
  });
export const listDotAutomations = (id: string, dotId: string | null = null) =>
  invoke<DotAutomationView[]>("list_dot_automations", { id, dotId });
export const setDotAutomationEnabled = (
  id: string,
  dotId: string | null,
  automationId: string,
  isEnabled: boolean,
) =>
  invoke<void>("set_dot_automation_enabled", {
    id,
    dotId,
    automationId,
    isEnabled,
  });
export const deleteDotAutomation = (
  id: string,
  dotId: string | null,
  automationId: string,
) => invoke<void>("delete_dot_automation", { id, dotId, automationId });
export const saveDotArtifactToWorkspace = (params: {
  workspacePath: string;
  relativePath: string;
  accountId?: string | null;
  libraryFileId?: string | null;
  textContent?: string | null;
}) =>
  invoke<string>("save_dot_artifact_to_workspace", {
    workspacePath: params.workspacePath,
    relativePath: params.relativePath,
    accountId: params.accountId ?? null,
    libraryFileId: params.libraryFileId ?? null,
    textContent: params.textContent ?? null,
  });
export const refreshDotAccountAt = (id: string) =>
  invoke<DotAccountView>("refresh_dot_account_at", { id });
export const peekDotAccountsLatest = () =>
  invoke<DotRoomLatestPeek[]>("peek_dot_accounts_latest");
export const listDotWorkspaceFiles = (
  workspacePath: string,
  query: string | null = null,
  limit = 200,
) =>
  invoke<DotWorkspaceFileEntry[]>("list_dot_workspace_files", {
    workspacePath,
    query,
    limit,
  });
export const readDotWorkspaceFileUpload = (workspacePath: string, relativePath: string) =>
  invoke<DotRoomUploadInput>("read_dot_workspace_file_upload", {
    workspacePath,
    relativePath,
  });
export const transcribeDotAudio = (
  id: string,
  audioBase64: string,
  mimeType: string | null = "audio/wav",
) => invoke<string>("transcribe_dot_audio", { id, audioBase64, mimeType });
export const captureDotDesktopScreenshot = (hideWindow = true) =>
  invoke<DotRoomUploadInput>("capture_dot_desktop_screenshot", { hideWindow });
export const listDotWorkspaceChanges = (workspacePath: string) =>
  invoke<DotWorkspaceChangeEntry[]>("list_dot_workspace_changes", { workspacePath });
export const readDotWorkspaceChangeDetail = (workspacePath: string, relativePath: string) =>
  invoke<DotWorkspaceChangeDetail>("read_dot_workspace_change_detail", {
    workspacePath,
    relativePath,
  });
