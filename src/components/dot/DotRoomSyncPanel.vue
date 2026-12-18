<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import "katex/dist/katex.min.css";
import {
  ArrowDown,
  ArrowUp,
  AtSign,
  Bot,
  Camera,
  ChevronRight,
  Copy,
  FileCode2,
  FolderInput,
  FolderPlus,
  GitCompareArrows,
  Globe,
  History,
  ImagePlus,
  KeyRound,
  LoaderCircle,
  Mic,
  MoreHorizontal,
  PanelRightClose,
  PanelRightOpen,
  Paperclip,
  Pause,
  Pencil,
  Play,
  PlugZap,
  RefreshCw,
  Reply,
  RotateCcw,
  Search,
  Send,
  Share2,
  Slash,
  SmilePlus,
  Sparkles,
  Square,
  Star,
  Volume2,
  VolumeX,
  X,
} from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import DotCloudBrowserPane from "$src/components/dot/DotCloudBrowserPane.vue";
import DotDropdownSelect, {
  type DotDropdownOption,
} from "$src/components/dot/DotDropdownSelect.vue";
import DotFilePreviewPane, {
  type DotAskForChangesPayload,
} from "$src/components/dot/DotFilePreviewPane.vue";
import DotHandoffModal from "$src/components/dot/DotHandoffModal.vue";
import DotInstructionsModal from "$src/components/dot/DotInstructionsModal.vue";
import DotMessageMinimap from "$src/components/dot/DotMessageMinimap.vue";
import DotPluginManagerModal from "$src/components/dot/DotPluginManagerModal.vue";
import DotRightDrawer from "$src/components/dot/DotRightDrawer.vue";
import DotSaveToWorkspaceModal, {
  type DotSaveWsSource,
} from "$src/components/dot/DotSaveToWorkspaceModal.vue";
import DotScreenshotAnnotatorModal from "$src/components/dot/DotScreenshotAnnotatorModal.vue";
import DotSlashTemplatesModal from "$src/components/dot/DotSlashTemplatesModal.vue";
import DotWorkspaceAttachModal from "$src/components/dot/DotWorkspaceAttachModal.vue";
import DotWorkspacePreviewPane from "$src/components/dot/DotWorkspacePreviewPane.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import {
  captureDotDesktopScreenshot,
  controlDotRuntime,
  deleteDotConnectorLink,
  dispatchDotMultiMessage,
  downloadDotLibraryFile,
  fetchDotRoomImage,
  getDotEnvStatus,
  importLocalCodexAuth,
  installDotMcpConnector,
  listDotActivityTopics,
  listDotAutomations,
  listDotConnectors,
  listDotLibraryFiles,
  listDotRoomMessagesBefore,
  listOfficialDots,
  reactDotRoomMessage,
  readDotWorkspaceFileUpload,
  sendDotRoomMessage,
  stopDotRoomWatch,
  syncDotRoom,
  type DotAccountView,
  type DotActivityTopicView,
  type DotAutomationView,
  type DotCollabEvent,
  type DotConnectorView,
  type DotDispatchTargetOutcome,
  type DotEnvironmentStatusView,
  type DotLibraryFileView,
  type DotPromptPreset,
  type DotRoomAttachmentView,
  type DotRoomMessageView,
  type DotRoomSyncEvent,
  type DotRoomUploadInput,
  type DotWorkspaceChangeEntry,
  type OfficialDotInfo,
} from "$lib/api/dot-accounts";
import {
  EMOJI_CATALOG,
  QUICK_REACTIONS,
  SUGGESTED_REACTIONS,
} from "$lib/dot/emoji-catalog";
import {
  formatDotClockTime,
  formatDotEnvStatus,
  formatDotFileSize,
  formatDotStepTime,
} from "$lib/dot/formatters";
import {
  loadSlashTemplates,
  type DotSlashTemplate,
} from "$lib/dot/slash-templates";
import { renderDotMarkdown } from "$lib/dot/render-markdown";
import {
  applySubagentResumePrefix,
  parseDetectedSubagents,
  prependEarlierMessages,
  reconcileRoomMessages,
  RoomRequestGuard,
} from "$lib/dot/room-state";
import { loadAccountRoomCache, saveAccountRoomCache } from "$lib/dot/room-cache";
import { speakingMessageId, stopSpeaking, toggleSpeakMessage } from "$lib/dot/speech-tts";
import { useDotStars } from "$lib/dot/use-dot-stars";
import { useDotVoice } from "$lib/dot/use-dot-voice";
import { openUrl } from "$lib/api/app-info";
import { getSharedSecret } from "$lib/api/secrets";
import { showToast } from "$lib/stores/toast";

interface PendingUpload extends DotRoomUploadInput {
  previewUrl: string | null;
  sizeBytes: number;
}

interface CollabDispatchCard {
  dispatchId: string;
  prompt: string;
  createdAt: string;
  outcomes: DotDispatchTargetOutcome[];
}

type UnifiedAtOption =
  | { kind: "all_dots"; key: string; label: string; subtitle: string }
  | { kind: "dot"; key: string; account: DotAccountView; label: string; subtitle: string; ready: boolean }
  | { kind: "connector"; key: string; conn: DotConnectorView; label: string; subtitle: string };

const props = defineProps<{
  account: DotAccountView;
  allAccounts: DotAccountView[];
  publicMcpUrl: string;
  tunnelRunning: boolean;
  jumpMessageId?: string | null;
  presets: DotPromptPreset[];
}>();

const emit = defineEmits<{
  openAuth: [account: DotAccountView];
  authUpdated: [];
  selectAccount: [accountId: string];
  refreshMcp: [];
  previewOpenChange: [open: boolean];
  openConnection: [];
  jumpHandled: [];
}>();

const dots = ref<OfficialDotInfo[]>([]);
const activeRoomId = ref<string>("");
const activeDot = computed(
  () => dots.value.find((d) => d.messagingRoomId === activeRoomId.value) ?? dots.value[0] ?? null,
);

const messages = ref<DotRoomMessageView[]>([]);
const connectors = ref<DotConnectorView[]>([]);
const syncing = ref(false);
const syncError = ref("");
const sending = ref(false);
const waitingReply = ref(false);
const autoSyncEnabled = ref(true);

const draftText = ref("");
const pendingUploads = ref<PendingUpload[]>([]);
const pendingTextPreview = ref<{ name: string; content: string } | null>(null);
const dragOver = ref(false);
const delegatedDotIds = ref<string[]>([]);
const includeCurrentDot = ref(true);
const collabDispatches = ref<CollabDispatchCard[]>([]);
const replyingTo = ref<DotRoomMessageView | null>(null);
const reactionPickerForId = ref<string | null>(null);
const reactionExpanded = ref(false);
const reactionSearch = ref("");

const filteredEmojis = computed(() => {
  const q = reactionSearch.value.trim().toLowerCase();
  if (!q) return EMOJI_CATALOG;
  return EMOJI_CATALOG.filter((item) => item.e.includes(q) || item.k.toLowerCase().includes(q));
});

function toggleReactionPicker(msgId: string) {
  if (reactionPickerForId.value === msgId) {
    reactionPickerForId.value = null;
    reactionExpanded.value = false;
    reactionSearch.value = "";
  } else {
    reactionPickerForId.value = msgId;
    reactionExpanded.value = false;
    reactionSearch.value = "";
  }
}

// Official Dot runtime menu (Pause / Resume / Reboot / Dot's Browser)
const dotMenuOpen = ref(false);
const dotSubmenu = ref<"sync" | null>(null);
const runtimeBusy = ref(false);
const envStatus = ref<DotEnvironmentStatusView | null>(null);

// Right Activity / Files / Customize Drawer
const drawerOpen = ref(false);
const drawerTab = ref<"activity" | "automations" | "files" | "customize">("activity");
const activityTopics = ref<DotActivityTopicView[]>([]);
const activityLoading = ref(false);
const automations = ref<DotAutomationView[]>([]);
const automationsLoading = ref(false);
const activeVisibleMsgId = ref<string | null>(null);
const highlightedMsgId = ref<string | null>(null);
let highlightTimer: number | null = null;
const libraryFiles = ref<DotLibraryFileView[]>([]);
const libraryFilesLoading = ref(false);
const downloadingFileId = ref<string | null>(null);
const previewFile = ref<DotLibraryFileView | null>(null);
const cloudBrowserOpen = ref(false);
const sendingFileChange = ref(false);

// Feature #5: Attach file from local registered workspace
const attachWsModalOpen = ref(false);

// Feature 3: One-click desktop screenshot + inline canvas annotator
const capturingScreenshot = ref(false);
const annotatorState = ref<{ src: string; name: string; replaceIdx: number | null } | null>(null);

// Feature 4: Local workspace recent changes / git diff + live HTML/MD split preview
const wsPreviewTarget = ref<{ workspacePath: string; relativePath: string } | null>(null);

// Feature #1: Auto-sync tunnel across all ready Dot accounts
const AUTO_SYNC_TUNNEL_KEY = "dot_auto_sync_tunnel_v1";
const autoSyncTunnelEnabled = ref(localStorage.getItem(AUTO_SYNC_TUNNEL_KEY) !== "0");
const batchSyncingTunnel = ref(false);
let lastAutoSyncedUrl = "";

// Feature #2: Load earlier messages + Ctrl+F in-room search
const loadingEarlier = ref(false);
const hasMoreHistory = ref(true);
const roomSearchOpen = ref(false);
const roomSearchQuery = ref("");
const roomSearchIdx = ref(0);
const roomSearchInputRef = ref<HTMLInputElement | null>(null);

// Feature #3: Cross-Dot Handoff modal & Peer Review
const handoffModalOpen = ref(false);

// Feature #5: Slash (/) prompt templates
const slashTemplates = ref<DotSlashTemplate[]>(loadSlashTemplates());
const slashPopupOpen = ref(false);
const slashQuery = ref("");
const slashActiveIdx = ref(0);
const slashModalOpen = ref(false);
const mentionPopupRef = ref<HTMLElement | null>(null);
const slashPopupRef = ref<HTMLElement | null>(null);
const atTriggerBtnRef = ref<HTMLElement | null>(null);
const slashTriggerBtnRef = ref<HTMLElement | null>(null);

// Feature #6: Save file / message to local Coding Tools workspace
const saveWsModalOpen = ref(false);
const saveWsSource = ref<DotSaveWsSource | null>(null);

const rightPaneOpen = computed(
  () => Boolean(previewFile.value) || cloudBrowserOpen.value || Boolean(wsPreviewTarget.value),
);

const roomRequestGuard = new RoomRequestGuard();

const detectedSubagents = computed(() => parseDetectedSubagents(messages.value));

const activeDraftSubagentId = computed(() => {
  const m = /^[!！]@([a-zA-Z0-9._-]+)(?:\s|$)/.exec(draftText.value.trimStart());
  return m?.[1] ?? null;
});

function toggleSubagentResumePrefix(subagentId: string) {
  draftText.value = applySubagentResumePrefix(draftText.value, subagentId);
  textareaRef.value?.focus();
}

async function quickSendRouterLs() {
  if (sending.value || !hasAccessToken.value || !activeRoomId.value) return;
  draftText.value = "!ls";
  await nextTick();
  await submitRoomMessage();
}

const matchedSearchMessages = computed(() => {
  const q = roomSearchQuery.value.trim().toLowerCase();
  if (!q) return [];
  return messages.value.filter(
    (m) =>
      m.text.toLowerCase().includes(q) ||
      m.attachments.some((a) => a.name.toLowerCase().includes(q)),
  );
});

const matchedSearchIdSet = computed(() => new Set(matchedSearchMessages.value.map((m) => m.id)));

const filteredSlashTemplates = computed(() => {
  const q = slashQuery.value.trim().toLowerCase();
  if (!q) return slashTemplates.value;
  return slashTemplates.value.filter(
    (t) =>
      t.command.toLowerCase().includes(q) ||
      t.title.toLowerCase().includes(q) ||
      t.prompt.toLowerCase().includes(q),
  );
});

async function syncTunnelAcrossAllAccounts(silent = false) {
  const liveUrl = props.publicMcpUrl.trim().replace(/\/+$/, "");
  if (!liveUrl || batchSyncingTunnel.value) return;
  const bearer = await getSharedSecret("bearer_token").catch(() => null);
  if (!bearer) {
    if (!silent) showToast("未读取到 Global MCP 的 Bearer Token，无法自动同步隧道", { kind: "warning" });
    return;
  }
  const readyAll = props.allAccounts.filter(
    (a) => a.authKind === "access_token" || a.authKind === "session+at",
  );
  if (!readyAll.length) return;

  batchSyncingTunnel.value = true;
  let updatedCount = 0;
  let failedCount = 0;
  try {
    for (const acc of readyAll) {
      try {
        const accConns = await listDotConnectors(acc.id);
        const stale = accConns.filter((c) => {
          if (!c.isCustomMcp) return false;
          const cur = (c.baseUrl || "").trim().replace(/\/+$/, "");
          return Boolean(cur) && cur !== liveUrl;
        });
        for (const conn of stale) {
          const authMode: "none" | "bearer" = conn.authType === "NONE" ? "none" : "bearer";
          await deleteDotConnectorLink(acc.id, conn.linkId, conn.connectorId).catch(() => {});
          await installDotMcpConnector({
            accountId: acc.id,
            name: conn.name || "Coding Tools MCP",
            description: conn.description || "Coding Tools MCP 本地与远程工作区开发工具",
            mcpUrl: liveUrl,
            authMode,
            bearerToken: bearer,
          });
          updatedCount += 1;
        }
        if (acc.id === props.account.id && stale.length > 0) {
          connectors.value = await listDotConnectors(acc.id);
        }
      } catch {
        failedCount += 1;
      }
    }
    lastAutoSyncedUrl = liveUrl;
    if (updatedCount > 0) {
      showToast(`已自动将 ${updatedCount} 个 Dot 账号的 MCP 插件同步到最新隧道地址`, {
        kind: "success",
        duration: 5000,
      });
    } else if (!silent) {
      showToast("所有已就绪 Dot 账号的 MCP 隧道地址均已是最新", { kind: "info" });
    }
    if (failedCount > 0 && !silent) {
      showToast(`有 ${failedCount} 个账号同步失败，可切换后单独重试`, { kind: "warning" });
    }
  } finally {
    batchSyncingTunnel.value = false;
  }
}

async function loadEarlierMessages() {
  if (loadingEarlier.value || !activeRoomId.value || !messages.value.length) return;
  const oldest = messages.value[0];
  if (!oldest) return;
  const targetAccountId = props.account.id;
  const targetRoomId = activeRoomId.value;
  loadingEarlier.value = true;
  const box = scrollRef.value;
  const prevScrollHeight = box?.scrollHeight ?? 0;
  const prevScrollTop = box?.scrollTop ?? 0;
  try {
    const older = await listDotRoomMessagesBefore(
      targetAccountId,
      targetRoomId,
      oldest.id,
      32,
    );
    if (props.account.id !== targetAccountId || activeRoomId.value !== targetRoomId) {
      return;
    }
    const { next, addedCount } = prependEarlierMessages(messages.value, older);
    if (addedCount === 0) {
      hasMoreHistory.value = false;
      showToast("已经到达该 Dot 房间的最早消息", { kind: "info" });
      return;
    }
    messages.value = next;
    prefetchMessageImages(older);
    if (older.length < 32) hasMoreHistory.value = false;
    await nextTick();
    if (box) {
      const delta = box.scrollHeight - prevScrollHeight;
      box.scrollTop = prevScrollTop + delta;
    }
  } catch (error) {
    showToast(String(error), { title: "加载更早消息失败", kind: "error" });
  } finally {
    loadingEarlier.value = false;
  }
}

async function openRoomSearch() {
  roomSearchOpen.value = true;
  await nextTick();
  roomSearchInputRef.value?.focus();
  roomSearchInputRef.value?.select();
}

function closeRoomSearch() {
  roomSearchOpen.value = false;
  roomSearchQuery.value = "";
  roomSearchIdx.value = 0;
}

function stepRoomSearch(dir: 1 | -1) {
  const hits = matchedSearchMessages.value;
  if (!hits.length) return;
  roomSearchIdx.value = (roomSearchIdx.value + dir + hits.length) % hits.length;
  jumpToMessage(hits[roomSearchIdx.value].id);
}

function handleGlobalKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    if (slashPopupOpen.value || mentionPopupOpen.value || dotMenuOpen.value) {
      slashPopupOpen.value = false;
      mentionPopupOpen.value = false;
      dotMenuOpen.value = false;
      dotSubmenu.value = null;
      return;
    }
  }
  if (
    (event.ctrlKey || event.metaKey) &&
    !event.shiftKey &&
    event.key.toLowerCase() === "f" &&
    hasAccessToken.value
  ) {
    event.preventDefault();
    void openRoomSearch();
    return;
  }
  if (event.altKey && event.shiftKey && event.key.toLowerCase() === "s" && hasAccessToken.value) {
    event.preventDefault();
    void handleCaptureScreenshot();
    return;
  }
  handleVoiceHoldKeydown(event);
}

function handleGlobalPointerDown(event: MouseEvent) {
  const target = event.target as Node | null;
  if (!target) return;
  if (slashPopupOpen.value) {
    const inPopup = slashPopupRef.value?.contains(target) ?? false;
    const inTrigger = slashTriggerBtnRef.value?.contains(target) ?? false;
    if (!inPopup && !inTrigger) {
      slashPopupOpen.value = false;
    }
  }
  if (mentionPopupOpen.value) {
    const inPopup = mentionPopupRef.value?.contains(target) ?? false;
    const inTrigger = atTriggerBtnRef.value?.contains(target) ?? false;
    if (!inPopup && !inTrigger) {
      mentionPopupOpen.value = false;
    }
  }
}

function handleGlobalKeyup(event: KeyboardEvent) {
  handleVoiceHoldKeyup(event);
}

async function requestPeerReviewForMessage(msg: DotRoomMessageView) {
  const peers = readyOtherAccounts.value;
  if (!peers.length) {
    showToast("请先给至少一个其它 Dot 账号（如 Dot 账号 2）导入 AT，即可一键交叉复核", {
      kind: "warning",
      duration: 5000,
    });
    return;
  }
  if (sending.value) return;
  const targetPeer = peers[0];
  const idx = messages.value.findIndex((m) => m.id === msg.id);
  let prevQuestion = "";
  for (let i = idx - 1; i >= 0; i--) {
    if (messages.value[i].sender === "user" && messages.value[i].text.trim()) {
      prevQuestion = messages.value[i].text.trim();
      break;
    }
  }
  const reviewPrompt = prevQuestion
    ? `请作为独立审阅者交叉复核以下问答，指出任何错误、遗漏或可改进之处，并给出你的修正建议：\n\n【原问题】\n${prevQuestion}\n\n【${activeDot.value?.displayName || props.account.name} 的回答】\n${msg.text}`
    : `请作为独立审阅者交叉复核以下内容，指出任何错误、遗漏或可改进之处，并给出修正建议：\n\n${msg.text}`;

  const dispatchId = `review_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
  collabDispatches.value = [
    ...collabDispatches.value.slice(-4),
    {
      dispatchId,
      prompt: `复核「${activeDot.value?.displayName || props.account.name}」的回答 → @${targetPeer.name}`,
      createdAt: new Date().toLocaleTimeString("zh-CN", {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hour12: false,
      }),
      outcomes: [
        {
          accountId: targetPeer.id,
          name: targetPeer.name,
          roomId: "",
          status: "sending",
          replyText: "",
          error: null,
        },
      ],
    },
  ];
  scrollToBottom();
  try {
    const results = await dispatchDotMultiMessage({
      dispatchId,
      sourceAccountId: props.account.id,
      targets: [{ accountId: targetPeer.id, roomId: null, name: targetPeer.name }],
      text: reviewPrompt,
      uploads: [],
    });
    const card = collabDispatches.value.find((c) => c.dispatchId === dispatchId);
    if (card) card.outcomes = results;
    scrollToBottom();
  } catch (error) {
    showToast(String(error), { title: "发起跨号复核失败", kind: "error" });
  }
}

function openHandoffModal() {
  dotMenuOpen.value = false;
  if (!readyOtherAccounts.value.length) {
    showToast("请先给至少一个其它 Dot 账号导入 AT，再执行跨号上下文接力", {
      kind: "warning",
      duration: 5000,
    });
    return;
  }
  handoffModalOpen.value = true;
}

function seedNewAutomationPrompt() {
  draftText.value = "请帮我创建一个定时任务：每天早上 08:30 执行，任务内容是：";
  textareaRef.value?.focus();
}

function pickSlashTemplate(tpl: DotSlashTemplate) {
  draftText.value = tpl.prompt;
  slashPopupOpen.value = false;
  slashQuery.value = "";
  textareaRef.value?.focus();
}

function triggerSlashMenu() {
  mentionPopupOpen.value = false;
  slashQuery.value = "";
  slashActiveIdx.value = 0;
  slashPopupOpen.value = !slashPopupOpen.value;
  textareaRef.value?.focus();
}

const {
  showStarredOnly,
  starredIdSet,
  starredMessagesInRoom,
  displayedMessages,
  loadStarredForAccount,
  toggleStarMessage,
  buildMergedConversationMarkdown,
} = useDotStars(
  () => props.account.id,
  () => activeDot.value?.displayName || props.account.name,
  messages,
  formatDotStepTime,
);

function exportNotesToWorkspace() {
  if (!messages.value.length) {
    showToast("当前对话暂无可导出的内容", { kind: "info" });
    return;
  }
  const { title, markdown } = buildMergedConversationMarkdown();
  openSaveToWorkspaceModal({ kind: "export_md", title, markdown });
}

function openAttachWorkspaceFileModal() {
  attachWsModalOpen.value = true;
}

function handleWorkspaceFileAttached(
  upload: DotRoomUploadInput,
  sizeBytes: number,
  relativePath: string,
) {
  pendingUploads.value.push({
    ...upload,
    previewUrl: upload.mimeType.startsWith("image/")
      ? `data:${upload.mimeType};base64,${upload.dataBase64}`
      : null,
    sizeBytes,
  });
  showToast(`已附加工作区文件：${relativePath}`, { kind: "success" });
  textareaRef.value?.focus();
}

async function handleCaptureScreenshot() {
  if (capturingScreenshot.value) return;
  capturingScreenshot.value = true;
  try {
    const shot = await captureDotDesktopScreenshot(true);
    annotatorState.value = {
      src: `data:${shot.mimeType};base64,${shot.dataBase64}`,
      name: shot.name,
      replaceIdx: null,
    };
  } catch (error) {
    showToast(String(error), { title: "截屏失败", kind: "error" });
  } finally {
    capturingScreenshot.value = false;
  }
}

function openAnnotatorForPending(idx: number) {
  const item = pendingUploads.value[idx];
  if (!item?.previewUrl) return;
  annotatorState.value = {
    src: item.previewUrl,
    name: item.name,
    replaceIdx: idx,
  };
}

function handleAnnotatorConfirm(upload: DotRoomUploadInput) {
  const cur = annotatorState.value;
  const previewUrl = `data:${upload.mimeType};base64,${upload.dataBase64}`;
  const sizeBytes = Math.round((upload.dataBase64.length * 3) / 4);
  const nextItem: PendingUpload = { ...upload, previewUrl, sizeBytes };
  if (cur?.replaceIdx !== null && cur?.replaceIdx !== undefined) {
    pendingUploads.value.splice(cur.replaceIdx, 1, nextItem);
  } else {
    pendingUploads.value.push(nextItem);
  }
  annotatorState.value = null;
  showToast("已将标注后的截图附带到输入框", { kind: "success" });
  textareaRef.value?.focus();
}

function openWorkspaceChangePreview(workspacePath: string, entry: DotWorkspaceChangeEntry) {
  if (!workspacePath.trim()) return;
  previewFile.value = null;
  cloudBrowserOpen.value = false;
  wsPreviewTarget.value = {
    workspacePath: workspacePath.trim(),
    relativePath: entry.relativePath,
  };
}

async function attachWorkspaceRelPath(workspacePath: string, relativePath: string) {
  try {
    const upload = await readDotWorkspaceFileUpload(workspacePath, relativePath);
    pendingUploads.value.push({
      ...upload,
      previewUrl: upload.mimeType.startsWith("image/")
        ? `data:${upload.mimeType};base64,${upload.dataBase64}`
        : null,
      sizeBytes: Math.round((upload.dataBase64.length * 3) / 4),
    });
    showToast(`已附加工作区文件：${relativePath}`, { kind: "success" });
    textareaRef.value?.focus();
  } catch (error) {
    showToast(String(error), { title: "附加文件失败", kind: "error" });
  }
}

function handleToggleSpeak(msg: DotRoomMessageView) {
  const ok = toggleSpeakMessage(msg.id, msg.text || "");
  if (!ok) {
    showToast("当前环境不支持语音朗读或消息为空", { kind: "info" });
  }
}

function persistRoomCacheSnapshot(roomId: string, list: DotRoomMessageView[]) {
  if (!roomId || !list.length) return;
  void saveAccountRoomCache({
    accountId: props.account.id,
    accountName: props.account.name,
    dotName: activeDot.value?.displayName || props.account.name,
    roomId,
    updatedAt: Date.now(),
    messages: list,
  });
}

function openSaveToWorkspaceModal(source: DotSaveWsSource) {
  saveWsSource.value = source;
  saveWsModalOpen.value = true;
}


const mentionPopupOpen = ref(false);
const mentionQuery = ref("");
const mentionActiveIdx = ref(0);

// Plugin manager modal
const pluginModalOpen = ref(false);

// Account official custom instructions modal
const instrModalOpen = ref(false);

const scrollRef = ref<HTMLElement | null>(null);
const textareaRef = ref<HTMLTextAreaElement | null>(null);
const fileInputRef = ref<HTMLInputElement | null>(null);
const imageDataUrls = ref<Record<string, string>>({});
const imageLoadingIds = ref<Record<string, boolean>>({});
const lightboxImage = ref<{ src: string; name: string } | null>(null);

function isImageAttachment(att: DotRoomAttachmentView): boolean {
  return (
    att.mimeType.startsWith("image/") ||
    /\.(png|jpe?g|webp|gif|bmp|svg)$/i.test(att.name)
  );
}

function prefetchMessageImages(list: DotRoomMessageView[]) {
  const rid = activeRoomId.value;
  const accId = props.account.id;
  if (!rid || !accId) return;
  for (const msg of list) {
    for (const att of msg.attachments) {
      if (!isImageAttachment(att) || !att.fileId) continue;
      const key = `${accId}:${att.fileId}`;
      if (imageDataUrls.value[key] || imageLoadingIds.value[key]) continue;
      imageLoadingIds.value = { ...imageLoadingIds.value, [key]: true };
      void fetchDotRoomImage(accId, rid, att.fileId, att.downloadUrl, att.mimeType)
        .then((dataUrl) => {
          imageDataUrls.value = { ...imageDataUrls.value, [key]: dataUrl };
        })
        .catch(() => {})
        .finally(() => {
          const next = { ...imageLoadingIds.value };
          delete next[key];
          imageLoadingIds.value = next;
        });
    }
  }
}

function imageUrlFor(att: DotRoomAttachmentView): string | null {
  return imageDataUrls.value[`${props.account.id}:${att.fileId}`] ?? null;
}

function isImageLoading(att: DotRoomAttachmentView): boolean {
  return Boolean(imageLoadingIds.value[`${props.account.id}:${att.fileId}`]);
}

const hasAccessToken = computed(
  () => props.account.authKind === "access_token" || props.account.authKind === "session+at",
);

const {
  voiceRecording,
  voiceTranscribing,
  voiceSeconds,
  voiceAutoSend,
  formatVoiceTimer,
  startVoiceDictation,
  cancelVoiceDictation,
  stopAndTranscribeVoice,
  handleVoiceHoldKeydown,
  handleVoiceHoldKeyup,
} = useDotVoice({
  accountId: () => props.account.id,
  activeRoomId,
  hasAccessToken,
  draftText,
  textareaRef,
  onAutoSend: submitRoomMessage,
});

const customConnectors = computed(() => connectors.value.filter((c) => c.isCustomMcp));

const staleCustomConnectors = computed(() => {
  if (!props.tunnelRunning) return [];
  const live = props.publicMcpUrl.trim().replace(/\/+$/, "");
  if (!live) return [];
  return customConnectors.value.filter((c) => {
    const cur = (c.baseUrl || "").trim().replace(/\/+$/, "");
    return Boolean(cur) && cur !== live;
  });
});

const mcpTunnelDisconnected = computed(
  () => !props.tunnelRunning && customConnectors.value.length > 0,
);

const rebindingConnectorId = ref<string | null>(null);

async function rebindConnectorToLiveTunnel(conn: DotConnectorView) {
  if (rebindingConnectorId.value !== null) return;
  const liveUrl = props.publicMcpUrl.trim();
  if (!liveUrl) {
    showToast("当前尚未获取到公网 MCP 地址，请先在「连接 AI 客户端」启动公网隧道", { kind: "warning" });
    return;
  }
  rebindingConnectorId.value = conn.connectorId;
  try {
    const bearer = await getSharedSecret("bearer_token").catch(() => null);
    const authMode: "none" | "bearer" = conn.authType === "NONE" ? "none" : "bearer";
    if (authMode === "bearer" && !bearer) {
      showToast("未读取到 Global MCP 的 Bearer Token，请在弹窗中手动填写", { kind: "warning" });
      await openPluginManager();
      return;
    }
    await deleteDotConnectorLink(props.account.id, conn.linkId, conn.connectorId).catch(() => {});
    await installDotMcpConnector({
      accountId: props.account.id,
      name: conn.name || "Coding Tools MCP",
      description: conn.description || "Coding Tools MCP 本地与远程工作区开发工具",
      mcpUrl: liveUrl,
      authMode,
      bearerToken: bearer || "",
    });
    connectors.value = await listDotConnectors(props.account.id);
    showToast(`已将「${conn.name}」同步到当前隧道地址：${liveUrl}`, { kind: "success", duration: 6000 });
  } catch (error) {
    connectors.value = await listDotConnectors(props.account.id).catch(() => connectors.value);
    showToast(String(error), { title: "同步隧道地址失败", kind: "error" });
  } finally {
    rebindingConnectorId.value = null;
  }
}

async function handleSelectOptionCard(msg: DotRoomMessageView, optionIdx: number, optionText: string) {
  if (sending.value || !activeRoomId.value) return;
  if (msg.optionPicker?.selected !== null && msg.optionPicker?.selected !== undefined) return;
  sending.value = true;
  waitingReply.value = true;
  try {
    const updated = await sendDotRoomMessage({
      accountId: props.account.id,
      roomId: activeRoomId.value,
      text: optionText,
      uploads: [],
      replyToMessageId: msg.id,
      optionPickerSelection: optionIdx,
      waitForReply: true,
    });
    messages.value = updated;
    prefetchMessageImages(updated);
    scrollToBottom();
  } catch (error) {
    showToast(String(error), { title: "提交选项失败", kind: "error" });
  } finally {
    sending.value = false;
    waitingReply.value = false;
  }
}
const messageMap = computed(() => {
  const m = new Map<string, DotRoomMessageView>();
  for (const item of messages.value) m.set(item.id, item);
  return m;
});

const dotDropdownOptions = computed<DotDropdownOption[]>(() =>
  dots.value.map((d) => ({
    value: d.messagingRoomId,
    label: d.displayName,
    badge: d.isPaused ? "已暂停" : undefined,
    iconKind: "dot",
  })),
);

function handleRoomStreamScroll() {
  const box = scrollRef.value;
  if (!box) return;
  const nodes = box.querySelectorAll<HTMLElement>("[data-msg-id]");
  if (!nodes.length) return;
  const threshold = box.scrollTop + box.clientHeight * 0.45;
  let active: string | null = nodes[0].dataset.msgId ?? null;
  for (const el of nodes) {
    if (el.offsetTop <= threshold) {
      active = el.dataset.msgId ?? active;
    }
  }
  activeVisibleMsgId.value = active;
}

function jumpToMessage(messageId: string) {
  const box = scrollRef.value;
  if (!box) return;
  const target = box.querySelector<HTMLElement>(`[data-msg-id="${CSS.escape(messageId)}"]`);
  if (!target) {
    showToast("原消息早于当前同步的 32 条记录，暂无法定位", { kind: "info" });
    return;
  }
  target.scrollIntoView({ behavior: "smooth", block: "center" });
  activeVisibleMsgId.value = messageId;
  highlightedMsgId.value = messageId;
  if (highlightTimer !== null) window.clearTimeout(highlightTimer);
  highlightTimer = window.setTimeout(() => {
    highlightedMsgId.value = null;
    highlightTimer = null;
  }, 1600);
}

function replyPreviewText(replyToId: string): string {
  const target = messageMap.value.get(replyToId);
  if (!target) return "点击定位原消息";
  const clean = (target.text || "")
    .replace(/```[\s\S]*?```/g, " [代码] ")
    .replace(/[*_`#>~]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  if (clean) return clean.length > 90 ? `${clean.slice(0, 90)}…` : clean;
  if (target.attachments.length) return `[附件] ${target.attachments[0].name}`;
  return "原消息";
}

function handleMarkdownLinkClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  const anchor = target?.closest("a.dot-md-link") as HTMLAnchorElement | null;
  if (!anchor) return;
  const href = anchor.href;
  if (!href || !/^https?:\/\//i.test(href)) return;
  event.preventDefault();
  event.stopPropagation();
  void openUrl(href).catch((error) => {
    showToast(String(error), { title: "打开链接失败", kind: "error" });
  });
}

const otherAccounts = computed(() =>
  props.allAccounts.filter((a) => a.id !== props.account.id),
);

const readyOtherAccounts = computed(() =>
  otherAccounts.value.filter(
    (a) => a.authKind === "access_token" || a.authKind === "session+at",
  ),
);

const selectedDelegatedAccounts = computed(() =>
  delegatedDotIds.value
    .map((id) => otherAccounts.value.find((a) => a.id === id))
    .filter((a): a is DotAccountView => Boolean(a)),
);

const unifiedAtOptions = computed<UnifiedAtOption[]>(() => {
  const q = mentionQuery.value.trim().toLowerCase();
  const items: UnifiedAtOption[] = [];

  if (readyOtherAccounts.value.length > 0) {
    const allLabel = "全部可用 Dot";
    if (!q || allLabel.toLowerCase().includes(q) || "all".includes(q) || "dot".includes(q)) {
      items.push({
        kind: "all_dots",
        key: "dot:all",
        label: allLabel,
        subtitle: `同时指派给当前 Dot 与其余 ${readyOtherAccounts.value.length} 个已就绪 Dot`,
      });
    }
  }
  for (const acc of otherAccounts.value) {
    const ready = acc.authKind === "access_token" || acc.authKind === "session+at";
    if (
      !q ||
      acc.name.toLowerCase().includes(q) ||
      acc.notes.toLowerCase().includes(q) ||
      "dot".includes(q)
    ) {
      items.push({
        kind: "dot",
        key: `dot:${acc.id}`,
        account: acc,
        label: acc.name,
        subtitle: ready
          ? `协同指派到该 Dot 房间${acc.notes ? ` · ${acc.notes}` : ""}`
          : "尚未导入 AT（导入后即可参与协同）",
        ready,
      });
    }
  }
  for (const conn of connectors.value) {
    if (
      !q ||
      conn.name.toLowerCase().includes(q) ||
      conn.connectorId.toLowerCase().includes(q) ||
      conn.description.toLowerCase().includes(q)
    ) {
      items.push({
        kind: "connector",
        key: `conn:${conn.linkId || conn.connectorId}`,
        conn,
        label: conn.name,
        subtitle: conn.description || conn.connectorId,
      });
    }
  }
  return items;
});

function scrollToBottom() {
  void nextTick(() => {
    const el = scrollRef.value;
    if (el) el.scrollTop = el.scrollHeight;
  });
}

const formatTime = formatDotClockTime;
const formatFileSize = formatDotFileSize;
const formatEnvStatus = formatDotEnvStatus;

async function loadRoomAndPlugins(silent = false) {
  emit("refreshMcp");
  if (!hasAccessToken.value) {
    roomRequestGuard.invalidate();
    dots.value = [];
    messages.value = [];
    connectors.value = [];
    syncError.value = "";
    return;
  }
  const targetAccountId = props.account.id;
  if (!silent && messages.value.length === 0) {
    const cached = await loadAccountRoomCache(targetAccountId);
    if (
      props.account.id === targetAccountId &&
      cached &&
      cached.messages.length > 0 &&
      messages.value.length === 0
    ) {
      messages.value = cached.messages;
      if (!activeRoomId.value && cached.roomId) activeRoomId.value = cached.roomId;
    }
  }
  if (!silent) syncing.value = true;
  syncError.value = "";
  try {
    const [dotList, connList] = await Promise.all([
      listOfficialDots(targetAccountId),
      listDotConnectors(targetAccountId).catch(() => [] as DotConnectorView[]),
    ]);
    if (props.account.id !== targetAccountId) return;
    dots.value = dotList;
    connectors.value = connList;
    if (!dotList.length) {
      roomRequestGuard.invalidate();
      activeRoomId.value = "";
      messages.value = [];
      syncError.value = "该账号下暂未发现已创建的 Dot，请先在 ChatGPT 网页初始化一次 Dot。";
      return;
    }
    const prevRoom = activeRoomId.value;
    if (!activeRoomId.value || !dotList.some((d) => d.messagingRoomId === activeRoomId.value)) {
      activeRoomId.value = dotList[0].messagingRoomId;
    }
    const targetRoomId = activeRoomId.value;
    const token = roomRequestGuard.begin(targetAccountId, targetRoomId);
    const snap = await syncDotRoom(targetAccountId, targetRoomId, 32);
    if (!roomRequestGuard.isCurrent(token)) return;
    const mode = prevRoom && prevRoom === targetRoomId && silent ? "merge" : "replace";
    messages.value = reconcileRoomMessages(messages.value, snap.messages, mode);
    persistRoomCacheSnapshot(targetRoomId, messages.value);
    prefetchMessageImages(snap.messages);
    void refreshEnvAndActivity();
    if (!silent) scrollToBottom();
  } catch (error) {
    if (props.account.id !== targetAccountId) return;
    syncError.value = String(error);
    if (!silent) showToast(String(error), { title: "同步官方 Dot 房间失败", kind: "error" });
  } finally {
    if (!silent) syncing.value = false;
  }
}

async function refreshEnvAndActivity() {
  if (!hasAccessToken.value || !activeDot.value) return;
  const dotId = activeDot.value.id;
  const [envRes, topicsRes, filesRes, autoRes] = await Promise.allSettled([
    getDotEnvStatus(props.account.id, dotId),
    listDotActivityTopics(props.account.id, dotId),
    listDotLibraryFiles(props.account.id, 50),
    listDotAutomations(props.account.id, dotId),
  ]);
  if (envRes.status === "fulfilled") envStatus.value = envRes.value;
  if (topicsRes.status === "fulfilled") activityTopics.value = topicsRes.value;
  if (filesRes.status === "fulfilled") libraryFiles.value = filesRes.value;
  if (autoRes.status === "fulfilled") automations.value = autoRes.value;
}

async function loadDrawerData(tab: "activity" | "automations" | "files" | "customize") {
  drawerTab.value = tab;
  drawerOpen.value = true;
  if (!hasAccessToken.value) return;
  if (tab === "activity") {
    activityLoading.value = true;
    try {
      activityTopics.value = await listDotActivityTopics(
        props.account.id,
        activeDot.value?.id ?? null,
      );
    } catch (error) {
      showToast(String(error), { title: "加载 Activity 失败", kind: "error" });
    } finally {
      activityLoading.value = false;
    }
  } else if (tab === "automations") {
    automationsLoading.value = true;
    try {
      automations.value = await listDotAutomations(
        props.account.id,
        activeDot.value?.id ?? null,
      );
    } catch (error) {
      showToast(String(error), { title: "加载定时任务失败", kind: "error" });
    } finally {
      automationsLoading.value = false;
    }
  } else if (tab === "files") {
    libraryFilesLoading.value = true;
    try {
      libraryFiles.value = await listDotLibraryFiles(props.account.id, 50);
    } catch (error) {
      showToast(String(error), { title: "拉取官方 Files 列表失败", kind: "error" });
    } finally {
      libraryFilesLoading.value = false;
    }
  } else if (tab === "customize") {
    libraryFilesLoading.value = true;
    try {
      const [envRes, filesRes] = await Promise.allSettled([
        getDotEnvStatus(props.account.id, activeDot.value?.id ?? null),
        listDotLibraryFiles(props.account.id, 50),
      ]);
      if (envRes.status === "fulfilled") envStatus.value = envRes.value;
      if (filesRes.status === "fulfilled") libraryFiles.value = filesRes.value;
    } finally {
      libraryFilesLoading.value = false;
    }
  }
}

async function handleDownloadLibraryFile(file: DotLibraryFileView) {
  if (downloadingFileId.value) return;
  downloadingFileId.value = file.id;
  try {
    const savedPath = await downloadDotLibraryFile(props.account.id, file.id, file.name);
    showToast(`已下载到：${savedPath}`, { kind: "success", duration: 6000 });
  } catch (error) {
    showToast(String(error), { title: "下载文件失败", kind: "error" });
  } finally {
    downloadingFileId.value = null;
  }
}

function openFilePreview(file: DotLibraryFileView) {
  cloudBrowserOpen.value = false;
  wsPreviewTarget.value = null;
  previewFile.value = file;
}

async function openChatAttachmentInPreview(att: DotRoomAttachmentView) {
  if (!hasAccessToken.value) return;
  let found = libraryFiles.value.find(
    (f) => f.name === att.name || (att.fileId && f.id.includes(att.fileId)),
  );
  if (!found) {
    const fresh = await listDotLibraryFiles(props.account.id, 50).catch(() => []);
    if (fresh.length) libraryFiles.value = fresh;
    found = libraryFiles.value.find(
      (f) => f.name === att.name || (att.fileId && f.id.includes(att.fileId)),
    );
  }
  if (found) {
    openFilePreview(found);
  } else {
    showToast(`未在文件库中找到「${att.name}」，可先在右侧「文件」面板刷新后打开`, { kind: "info" });
  }
}

function closeFilePreview() {
  previewFile.value = null;
}

function openCloudBrowserPane() {
  dotMenuOpen.value = false;
  previewFile.value = null;
  wsPreviewTarget.value = null;
  cloudBrowserOpen.value = true;
}

function closeCloudBrowserPane() {
  cloudBrowserOpen.value = false;
}

async function handleAskForFileChanges(payload: DotAskForChangesPayload) {
  if (!activeRoomId.value) {
    showToast("尚未同步到官方 Dot 房间，请先点击「同步对话」", { kind: "warning" });
    return;
  }
  if (sendingFileChange.value || sending.value) return;
  sendingFileChange.value = true;
  sending.value = true;
  waitingReply.value = true;
  try {
    let text = "";
    if (payload.selectedQuote) {
      const quoted = payload.selectedQuote
        .split(/\r?\n/)
        .map((line) => `> ${line}`)
        .join("\n");
      text = `针对文件「${payload.file.name}」中的以下选中内容：\n${quoted}\n\n${payload.instruction}`;
    } else {
      const loc = payload.pageHint ? `（位置：${payload.pageHint}）` : "";
      text = `针对文件「${payload.file.name}」${loc}：\n${payload.instruction}`;
    }
    const uploads = payload.cropUpload ? [payload.cropUpload] : [];
    const updated = await sendDotRoomMessage({
      accountId: props.account.id,
      roomId: activeRoomId.value,
      text,
      uploads,
      replyToMessageId: null,
      waitForReply: true,
    });
    messages.value = updated;
    prefetchMessageImages(updated);
    scrollToBottom();
    showToast(`已将针对「${payload.file.name}」的修改请求发给 Dot`, { kind: "success" });
  } catch (error) {
    showToast(String(error), { title: "发送修改意见失败", kind: "error" });
  } finally {
    sendingFileChange.value = false;
    sending.value = false;
    waitingReply.value = false;
  }
}

function followUpTopicInComposer(topic: DotActivityTopicView) {
  draftText.value = `关于活动「${topic.title}」：`;
  textareaRef.value?.focus();
}

async function handleDotRuntimeAction(action: "pause" | "resume" | "wake" | "reboot") {
  if (!activeDot.value || runtimeBusy.value) return;
  dotMenuOpen.value = false;
  runtimeBusy.value = true;
  const labelMap = { pause: "暂停", resume: "恢复", wake: "唤醒", reboot: "重启环境" };
  try {
    const next = await controlDotRuntime(props.account.id, activeDot.value.id, action);
    envStatus.value = next;
    await loadRoomAndPlugins(true);
    showToast(`已执行：${labelMap[action]} Dot`, { kind: "success" });
  } catch (error) {
    showToast(String(error), { title: `${labelMap[action]}失败`, kind: "error" });
  } finally {
    runtimeBusy.value = false;
  }
}

async function handleMessageReaction(msg: DotRoomMessageView, emoji: string) {
  if (!activeRoomId.value) return;
  reactionPickerForId.value = null;
  reactionExpanded.value = false;
  reactionSearch.value = "";
  const already = msg.reactions.some((r) => r.emoji === emoji && r.reacted);
  try {
    await reactDotRoomMessage(props.account.id, activeRoomId.value, msg.id, already ? null : emoji);
    await refreshRoomOnly(true);
  } catch (error) {
    showToast(String(error), { title: "表情回应失败", kind: "error" });
  }
}

function startReplyTo(msg: DotRoomMessageView) {
  replyingTo.value = msg;
  delegatedDotIds.value = [];
  textareaRef.value?.focus();
}

function mergeLatestMessages(latest: DotRoomMessageView[]): DotRoomMessageView[] {
  return reconcileRoomMessages(messages.value, latest, "merge");
}

async function refreshRoomOnly(silent = true, replace = false) {
  if (!hasAccessToken.value || !activeRoomId.value || sending.value) return;
  const targetAccountId = props.account.id;
  const targetRoomId = activeRoomId.value;
  const token = roomRequestGuard.begin(targetAccountId, targetRoomId);
  if (replace) {
    messages.value = [];
    hasMoreHistory.value = true;
    replyingTo.value = null;
    syncError.value = "";
  }
  try {
    const snap = await syncDotRoom(targetAccountId, targetRoomId, 32);
    if (!roomRequestGuard.isCurrent(token)) return;
    const prevLast = messages.value.at(-1);
    const nextLast = snap.messages.at(-1);
    const merged = reconcileRoomMessages(
      messages.value,
      snap.messages,
      replace ? "replace" : "merge",
    );
    const changed =
      replace ||
      merged.length !== messages.value.length ||
      prevLast?.id !== nextLast?.id ||
      prevLast?.updatedAt !== nextLast?.updatedAt ||
      prevLast?.text !== nextLast?.text;
    if (changed) {
      const hadNewTail = prevLast?.id !== nextLast?.id;
      messages.value = merged;
      persistRoomCacheSnapshot(targetRoomId, merged);
      prefetchMessageImages(snap.messages);
      if (replace || hadNewTail) scrollToBottom();
    }
  } catch (error) {
    if (!roomRequestGuard.isCurrent(token)) return;
    if (!silent) showToast(String(error), { title: "刷新对话失败", kind: "error" });
  }
}

async function handleImportLocalCodex() {
  try {
    await importLocalCodexAuth(props.account.id);
    showToast("已导入本机 ~/.codex/auth.json，正在同步官方 Dot 房间…", { kind: "success" });
    emit("authUpdated");
  } catch (error) {
    showToast(String(error), { title: "导入本机 Codex 登录失败", kind: "error" });
  }
}

function openPluginManager() {
  emit("refreshMcp");
  pluginModalOpen.value = true;
}

async function testConnectorInDot(conn: DotConnectorView) {
  pluginModalOpen.value = false;
  draftText.value = `@${conn.name} 请调用 workspace_list 测试连接，并列出当前可用的项目工作区。`;
  await nextTick();
  await submitRoomMessage();
}

function openInstructionsModal() {
  dotMenuOpen.value = false;
  instrModalOpen.value = true;
}

function previewPendingUpload(item: PendingUpload) {
  if (item.previewUrl) {
    lightboxImage.value = { src: item.previewUrl, name: item.name };
    return;
  }
  const mime = (item.mimeType || "").toLowerCase();
  const isTextLike =
    mime.startsWith("text/") ||
    mime.includes("json") ||
    mime.includes("xml") ||
    /\.(md|txt|json|html|htm|css|js|ts|tsx|jsx|vue|py|rs|yml|yaml|toml|csv|svg|sql|sh|ps1|log)$/i.test(
      item.name,
    );
  if (isTextLike && item.dataBase64) {
    try {
      const bin = atob(item.dataBase64);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const text = new TextDecoder("utf-8", { fatal: false }).decode(bytes);
      pendingTextPreview.value = { name: item.name, content: text };
      return;
    } catch {
      // fall through
    }
  }
  showToast(`待发送附件：${item.name}（${formatFileSize(item.sizeBytes)}）`, { kind: "info" });
}

function handleComposerInput() {
  const el = textareaRef.value;
  if (!el) return;
  const cursor = el.selectionStart ?? draftText.value.length;
  const before = draftText.value.slice(0, cursor);
  const slashMatch = /^\/([^\s/]*)$/.exec(before);
  if (slashMatch) {
    slashQuery.value = slashMatch[1] ?? "";
    slashPopupOpen.value = true;
    slashActiveIdx.value = 0;
    mentionPopupOpen.value = false;
    return;
  }
  slashPopupOpen.value = false;
  const match = /(?:^|\s)@([^\s@]*)$/.exec(before);
  if (match) {
    mentionQuery.value = match[1] ?? "";
    mentionPopupOpen.value = true;
    mentionActiveIdx.value = 0;
  } else {
    mentionPopupOpen.value = false;
  }
}

function stripTrailingAtQuery() {
  const el = textareaRef.value;
  if (el) {
    const cursor = el.selectionStart ?? draftText.value.length;
    const before = draftText.value.slice(0, cursor);
    const after = draftText.value.slice(cursor);
    const cleaned = before.replace(/(^|\s)@[^\s@]*$/, "$1");
    draftText.value = `${cleaned}${after}`;
  }
}

function pickAtOption(opt: UnifiedAtOption) {
  if (opt.kind === "all_dots") {
    delegatedDotIds.value = readyOtherAccounts.value.map((a) => a.id);
    includeCurrentDot.value = true;
    stripTrailingAtQuery();
  } else if (opt.kind === "dot") {
    if (!opt.ready) {
      showToast(`请先给「${opt.account.name}」导入 AT，再指派协同任务`, { kind: "warning" });
      return;
    }
    if (!delegatedDotIds.value.includes(opt.account.id)) {
      delegatedDotIds.value = [...delegatedDotIds.value, opt.account.id];
    }
    stripTrailingAtQuery();
  } else {
    const el = textareaRef.value;
    if (el) {
      const cursor = el.selectionStart ?? draftText.value.length;
      const before = draftText.value.slice(0, cursor);
      const after = draftText.value.slice(cursor);
      const replaced = /[!！][^\s@]*@[^\s@]*$/.test(before)
        ? before.replace(/([!！][^\s@]*)@[^\s@]*$/, `$1 @${opt.conn.name} `)
        : before.replace(/(^|\s)@[^\s@]*$/, `$1@${opt.conn.name} `);
      draftText.value = `${replaced}${after}`;
    } else {
      const sep = /[!！][^\s]*$/.test(draftText.value) ? " " : "";
      draftText.value = `${draftText.value}${sep}@${opt.conn.name} `;
    }
  }
  mentionPopupOpen.value = false;
  mentionQuery.value = "";
  textareaRef.value?.focus();
}

function removeDelegatedDot(accountId: string) {
  delegatedDotIds.value = delegatedDotIds.value.filter((id) => id !== accountId);
}

function forwardOutcomeToCurrentDot(outcome: DotDispatchTargetOutcome) {
  const snippet = outcome.replyText.trim();
  if (!snippet) return;
  draftText.value = `以下是协同账号「${outcome.name}」给出的结果，请结合你的理解进行交叉审查并汇总最终方案：\n\n${snippet}`;
  delegatedDotIds.value = [];
  textareaRef.value?.focus();
}

function triggerAtMenu() {
  slashPopupOpen.value = false;
  if (mentionPopupOpen.value) {
    mentionPopupOpen.value = false;
    return;
  }
  if (!draftText.value.endsWith("@")) {
    draftText.value = draftText.value ? `${draftText.value} @` : "@";
  }
  mentionQuery.value = "";
  mentionPopupOpen.value = true;
  mentionActiveIdx.value = 0;
  void nextTick(() => textareaRef.value?.focus());
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(new Error(`读取文件 ${file.name} 失败`));
    reader.readAsDataURL(file);
  });
}

async function ingestFiles(fileList: FileList | File[]) {
  for (const file of Array.from(fileList)) {
    if (file.size > 25 * 1024 * 1024) {
      showToast(`文件 ${file.name} 超过 25MB 限制`, { kind: "warning" });
      continue;
    }
    const dataUrl = await readAsDataUrl(file);
    const mime = file.type || "application/octet-stream";
    pendingUploads.value.push({
      name: file.name || `paste-${Date.now()}.png`,
      mimeType: mime,
      dataBase64: dataUrl,
      previewUrl: mime.startsWith("image/") ? dataUrl : null,
      sizeBytes: file.size,
    });
  }
}

async function handlePaste(event: ClipboardEvent) {
  const items = event.clipboardData?.items;
  if (!items) return;
  const files: File[] = [];
  for (const item of Array.from(items)) {
    if (item.kind === "file") {
      const f = item.getAsFile();
      if (f) files.push(f);
    }
  }
  if (files.length > 0) {
    event.preventDefault();
    await ingestFiles(files);
    showToast(`已添加 ${files.length} 个粘贴的图片/文件`, { kind: "success" });
  }
}

async function handleDrop(event: DragEvent) {
  dragOver.value = false;
  const files = event.dataTransfer?.files;
  if (files && files.length > 0) {
    await ingestFiles(files);
  }
}

async function handleFileInput(event: Event) {
  const input = event.target as HTMLInputElement;
  if (input.files && input.files.length > 0) {
    await ingestFiles(input.files);
  }
  input.value = "";
}

function handleComposerKeydown(event: KeyboardEvent) {
  if (slashPopupOpen.value && filteredSlashTemplates.value.length > 0) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      slashActiveIdx.value = (slashActiveIdx.value + 1) % filteredSlashTemplates.value.length;
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      slashActiveIdx.value =
        (slashActiveIdx.value - 1 + filteredSlashTemplates.value.length) %
        filteredSlashTemplates.value.length;
      return;
    }
    if (event.key === "Enter" || event.key === "Tab") {
      event.preventDefault();
      pickSlashTemplate(filteredSlashTemplates.value[slashActiveIdx.value]);
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      slashPopupOpen.value = false;
      return;
    }
  }
  if (mentionPopupOpen.value && unifiedAtOptions.value.length > 0) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      mentionActiveIdx.value = (mentionActiveIdx.value + 1) % unifiedAtOptions.value.length;
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      mentionActiveIdx.value =
        (mentionActiveIdx.value - 1 + unifiedAtOptions.value.length) %
        unifiedAtOptions.value.length;
      return;
    }
    if (event.key === "Enter" || event.key === "Tab") {
      event.preventDefault();
      pickAtOption(unifiedAtOptions.value[mentionActiveIdx.value]);
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      mentionPopupOpen.value = false;
      return;
    }
  }
  if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    void submitRoomMessage();
  }
}

async function submitRoomMessage() {
  if (sending.value) return;
  const peerTargets = selectedDelegatedAccounts.value;
  const isMultiCollab = peerTargets.length > 0;
  if (!isMultiCollab && !activeRoomId.value) {
    showToast("尚未同步到官方 Dot 房间，请先点击「同步对话」", { kind: "warning" });
    return;
  }
  const text = draftText.value.trim();
  if (!text && pendingUploads.value.length === 0) return;

  sending.value = true;
  waitingReply.value = true;
  mentionPopupOpen.value = false;

  const uploads = pendingUploads.value.map(({ name, mimeType, dataBase64 }) => ({
    name,
    mimeType,
    dataBase64,
  }));
  draftText.value = "";
  pendingUploads.value = [];

  try {
    if (isMultiCollab) {
      const targets = [
        ...(includeCurrentDot.value && activeRoomId.value
          ? [{ accountId: props.account.id, roomId: activeRoomId.value, name: props.account.name }]
          : []),
        ...peerTargets.map((acc) => ({ accountId: acc.id, roomId: null, name: acc.name })),
      ];
      const dispatchId = `collab_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
      collabDispatches.value = [
        ...collabDispatches.value.slice(-4),
        {
          dispatchId,
          prompt: text || `（${uploads.length} 个附件）`,
          createdAt: new Date().toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false }),
          outcomes: targets.map((t) => ({
            accountId: t.accountId,
            name: t.name,
            roomId: t.roomId ?? "",
            status: "sending",
            replyText: "",
            error: null,
          })),
        },
      ];
      scrollToBottom();
      const results = await dispatchDotMultiMessage({
        dispatchId,
        sourceAccountId: props.account.id,
        targets,
        text,
        uploads,
      });
      const card = collabDispatches.value.find((c) => c.dispatchId === dispatchId);
      if (card) card.outcomes = results;
      if (includeCurrentDot.value) await refreshRoomOnly(true);
      scrollToBottom();
    } else {
      const replyId = replyingTo.value?.id ?? null;
      replyingTo.value = null;
      const updated = await sendDotRoomMessage({
        accountId: props.account.id,
        roomId: activeRoomId.value,
        text,
        uploads,
        replyToMessageId: replyId,
        waitForReply: true,
      });
      messages.value = updated;
      prefetchMessageImages(updated);
      scrollToBottom();
    }
  } catch (error) {
    showToast(String(error), { title: "发送到官方 Dot 失败", kind: "error" });
  } finally {
    sending.value = false;
    waitingReply.value = false;
  }
}

async function handleStopWatch() {
  try {
    await stopDotRoomWatch(props.account.id);
    waitingReply.value = false;
  } catch {}
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    showToast("已复制", { kind: "success" });
  } catch {}
}

let unlistenSync: UnlistenFn | null = null;
let unlistenCollab: UnlistenFn | null = null;
let autoSyncTimer: number | null = null;

onMounted(() => {
  loadStarredForAccount(props.account.id);
  window.addEventListener("keydown", handleGlobalKeydown);
  window.addEventListener("keyup", handleGlobalKeyup);
  window.addEventListener("mousedown", handleGlobalPointerDown, true);
  void listen<DotRoomSyncEvent>("dot-room-sync", (event) => {
    const ev = event.payload;
    if (ev.accountId !== props.account.id || ev.roomId !== activeRoomId.value) return;
    messages.value = mergeLatestMessages(ev.messages);
    persistRoomCacheSnapshot(ev.roomId, messages.value);
    prefetchMessageImages(ev.messages);
    waitingReply.value = ev.waiting;
    scrollToBottom();
  }).then((fn) => {
    unlistenSync = fn;
  });

  void listen<DotCollabEvent>("dot-collab-event", (event) => {
    const ev = event.payload;
    if (ev.sourceAccountId !== props.account.id) return;
    const card = collabDispatches.value.find((c) => c.dispatchId === ev.dispatchId);
    if (!card) return;
    const idx = card.outcomes.findIndex((o) => o.accountId === ev.outcome.accountId);
    if (idx >= 0) card.outcomes[idx] = ev.outcome;
    else card.outcomes.push(ev.outcome);
    scrollToBottom();
  }).then((fn) => {
    unlistenCollab = fn;
  });

  autoSyncTimer = window.setInterval(() => {
    if (autoSyncEnabled.value && hasAccessToken.value && activeRoomId.value && !sending.value) {
      void refreshRoomOnly(true);
    }
  }, 6000);

  void loadRoomAndPlugins();
});

onBeforeUnmount(() => {
  cancelVoiceDictation();
  stopSpeaking();
  window.removeEventListener("keydown", handleGlobalKeydown);
  window.removeEventListener("keyup", handleGlobalKeyup);
  window.removeEventListener("mousedown", handleGlobalPointerDown, true);
  unlistenSync?.();
  unlistenCollab?.();
  if (autoSyncTimer !== null) window.clearInterval(autoSyncTimer);
  if (highlightTimer !== null) window.clearTimeout(highlightTimer);
});

watch(autoSyncTunnelEnabled, (val) => {
  try {
    localStorage.setItem(AUTO_SYNC_TUNNEL_KEY, val ? "1" : "0");
  } catch {
    // ignore
  }
  if (val && props.tunnelRunning && props.publicMcpUrl.trim()) {
    void syncTunnelAcrossAllAccounts(true);
  }
});

watch(
  () => [props.tunnelRunning, props.publicMcpUrl, staleCustomConnectors.value.length] as const,
  ([running, liveUrl, staleCount]) => {
    const norm = liveUrl.trim().replace(/\/+$/, "");
    if (!running || !autoSyncTunnelEnabled.value || !norm || staleCount === 0) return;
    if (lastAutoSyncedUrl === norm) return;
    void syncTunnelAcrossAllAccounts(true);
  },
);

watch(roomSearchQuery, () => {
  roomSearchIdx.value = 0;
  const first = matchedSearchMessages.value[0];
  if (first) jumpToMessage(first.id);
});

watch(
  () => [props.account.id, props.account.authKind],
  () => {
    roomRequestGuard.invalidate();
    loadStarredForAccount(props.account.id);
    showStarredOnly.value = false;
    activeRoomId.value = "";
    delegatedDotIds.value = [];
    replyingTo.value = null;
    dotMenuOpen.value = false;
    envStatus.value = null;
    activityTopics.value = [];
    automations.value = [];
    libraryFiles.value = [];
    previewFile.value = null;
    cloudBrowserOpen.value = false;
    hasMoreHistory.value = true;
    closeRoomSearch();
    wsPreviewTarget.value = null;
    void loadRoomAndPlugins();
  },
);

watch(
  () => props.jumpMessageId,
  async (msgId) => {
    if (!msgId) return;
    if (!messages.value.some((m) => m.id === msgId)) {
      const cached = await loadAccountRoomCache(props.account.id);
      if (cached?.messages.some((m) => m.id === msgId)) {
        messages.value = cached.messages;
      }
    }
    await nextTick();
    jumpToMessage(msgId);
    emit("jumpHandled");
  },
);

watch(rightPaneOpen, (val) => {
  emit("previewOpenChange", val);
});

watch(activeRoomId, (rid, prev) => {
  if (rid && prev && rid !== prev) {
    roomRequestGuard.setContext(props.account.id, rid);
    void refreshRoomOnly(false, true);
  }
});
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col bg-[var(--ui-bg)]" @click="handleMarkdownLinkClick">
    <!-- Top Official Dot Room Sync & Plugin Bar -->
    <div class="flex shrink-0 flex-nowrap items-center justify-between gap-2 border-b border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-1.5">
      <div class="flex min-w-0 flex-nowrap items-center gap-1.5">
        <DotDropdownSelect
          v-if="dots.length > 0"
          v-model="activeRoomId"
          :options="dotDropdownOptions"
          aria-label="选择当前账号的官方 Dot"
          menu-width-class="w-56"
          class="max-w-[168px] shrink"
        />
        <span v-else class="truncate text-xs font-medium text-[var(--ui-text-secondary)]">
          {{ account.name }} · 官方 Dot
        </span>

        <button
          type="button"
          class="inline-flex h-7.5 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full border px-2.5 text-xs transition"
          :class="
            mcpTunnelDisconnected
              ? 'border-[var(--ui-danger)]/50 bg-[var(--ui-danger-soft)] text-[var(--ui-danger)]'
              : staleCustomConnectors.length > 0
              ? 'border-[var(--ui-warning)]/50 bg-[var(--ui-warning-soft)] text-[var(--ui-warning)]'
              : customConnectors.length > 0
                ? 'border-[var(--ui-success)]/40 bg-[var(--ui-success-soft)] text-[var(--ui-success)]'
                : 'border-[var(--ui-accent)]/40 bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]'
          "
          :title="
            mcpTunnelDisconnected
              ? `ChatGPT 侧已安装 ${customConnectors.length} 个 MCP 插件，但本机公网隧道当前已停止，Dot 暂时无法连通；请点击顶部「一键重连」或此处检查`
              : staleCustomConnectors.length > 0
                ? '已安装插件的地址与当前最新公网隧道不一致，点击同步更新'
                : '管理当前账号在 ChatGPT 侧安装的官方 MCP 插件'
          "
          @click="openPluginManager"
        >
          <PlugZap :size="13" />
          <span>
            {{
              mcpTunnelDisconnected
                ? `MCP (${customConnectors.length} · 隧道断开)`
                : staleCustomConnectors.length > 0
                ? "MCP 需同步"
                : customConnectors.length > 0
                  ? `MCP (${customConnectors.length} · 已连通)`
                  : "MCP (0)"
            }}
          </span>
        </button>

        <BaseButton
          v-if="staleCustomConnectors.length > 0 && publicMcpUrl"
          class="shrink-0 whitespace-nowrap"
          variant="primary"
          size="sm"
          :busy="rebindingConnectorId !== null || batchSyncingTunnel"
          title="Cloudflare 临时隧道重启后域名变化，点击自动把已装 MCP 插件同步到最新隧道地址"
          @click="rebindConnectorToLiveTunnel(staleCustomConnectors[0])"
        >
          <RefreshCw :size="12.5" />
          <span>同步隧道</span>
        </BaseButton>

        <BaseButton
          v-if="hasAccessToken"
          class="shrink-0 whitespace-nowrap"
          variant="ghost"
          size="sm"
          title="读取或一键写入当前 Dot 的 GPT-6.3 Astra 自定义指令"
          @click="openInstructionsModal"
        >
          <Sparkles :size="13" />
          <span>6.3 指令</span>
        </BaseButton>

        <!-- Official Dot Control Menu (Browser / Pause / Resume / Reboot) -->
        <div v-if="hasAccessToken && activeDot" class="relative shrink-0">
          <button
            type="button"
            class="inline-flex h-7.5 items-center gap-1 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 text-xs text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
            :disabled="runtimeBusy"
            title="Dot 控制：云端浏览器 / 复制导出 / 同步与环境"
            @click="dotMenuOpen = !dotMenuOpen; dotSubmenu = null"
          >
            <MoreHorizontal :size="14" />
            <span v-if="envStatus?.isPaused || activeDot.isPaused" class="text-[var(--ui-warning)]">已暂停</span>
          </button>

          <div
            v-if="dotMenuOpen"
            class="fixed inset-0 z-20"
            @click="dotMenuOpen = false; dotSubmenu = null"
          />
          <div
            v-if="dotMenuOpen"
            class="dot-solid-popover absolute left-0 top-full z-30 mt-1.5 w-56 rounded-2xl border border-[var(--ui-line-strong)] p-1.5 text-xs shadow-2xl"
          >
            <div class="mb-1 border-b border-[var(--ui-line)]/80 px-2.5 py-1.5 text-[10.5px] text-[var(--ui-text-muted)]">
              环境状态：{{ formatEnvStatus(envStatus?.status || activeDot.status) }}
              <span v-if="envStatus?.remoteDesktopStatus">· 浏览器{{ formatEnvStatus(envStatus.remoteDesktopStatus) }}</span>
            </div>

            <button
              type="button"
              class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-text)] hover:bg-[var(--ui-surface-hover)]"
              @mouseenter="dotSubmenu = null"
              @click="openCloudBrowserPane"
            >
              <span class="inline-flex items-center gap-2">
                <Globe :size="13.5" class="text-[var(--ui-accent)]" />
                <span>打开 Dot 云端浏览器</span>
              </span>
            </button>

            <button
              type="button"
              class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-text)] hover:bg-[var(--ui-surface-hover)]"
              @mouseenter="dotSubmenu = null"
              @click="openHandoffModal"
            >
              <span class="inline-flex items-center gap-2">
                <Share2 :size="13.5" class="text-[var(--ui-accent)]" />
                <span>打包上下文转交另一号</span>
              </span>
            </button>

            <button
              type="button"
              class="flex w-full items-center gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-text)] hover:bg-[var(--ui-surface-hover)]"
              @mouseenter="dotSubmenu = null"
              @click="dotMenuOpen = false; dotSubmenu = null; exportNotesToWorkspace()"
            >
              <FolderInput :size="13.5" class="text-[var(--ui-accent)]" />
              <span>{{ starredMessagesInRoom.length ? "导出收藏为 Markdown" : "导出对话为 Markdown" }}</span>
            </button>

            <!-- Codex-style Nested Submenu: 同步与隧道 > -->
            <div class="relative" @mouseenter="dotSubmenu = 'sync'">
              <button
                type="button"
                class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-text)] transition hover:bg-[var(--ui-surface-hover)]"
                :class="dotSubmenu === 'sync' ? 'bg-[var(--ui-surface-hover)]' : ''"
                @click="dotSubmenu = dotSubmenu === 'sync' ? null : 'sync'"
              >
                <span class="inline-flex items-center gap-2">
                  <PlugZap :size="13.5" class="text-[var(--ui-success)]" />
                  <span>同步与隧道</span>
                </span>
                <ChevronRight :size="13" class="text-[var(--ui-text-muted)]" />
              </button>
              <div
                v-if="dotSubmenu === 'sync'"
                class="absolute left-full top-0 z-40 pl-1.5"
              >
                <div class="dot-solid-popover w-52 rounded-2xl border border-[var(--ui-line-strong)] p-1.5 text-xs shadow-2xl">
                <label class="flex cursor-pointer items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-[var(--ui-text)] hover:bg-[var(--ui-surface-hover)]">
                  <span>隧道变化自动同步</span>
                  <input v-model="autoSyncTunnelEnabled" type="checkbox" />
                </label>
                <label class="flex cursor-pointer items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-[var(--ui-text)] hover:bg-[var(--ui-surface-hover)]">
                  <span>自动轮询新消息</span>
                  <input v-model="autoSyncEnabled" type="checkbox" />
                </label>
                <button
                  type="button"
                  class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-accent)] hover:bg-[var(--ui-surface-hover)]"
                  @click="dotMenuOpen = false; dotSubmenu = null; emit('openConnection')"
                >
                  <span>配置 / 重启公网隧道</span>
                  <ChevronRight :size="12" />
                </button>
                </div>
              </div>
            </div>

            <button
              type="button"
              class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-text)] hover:bg-[var(--ui-surface-hover)]"
              @mouseenter="dotSubmenu = null"
              @click="dotMenuOpen = false; dotSubmenu = null; emit('openAuth', account)"
            >
              <span class="inline-flex items-center gap-2">
                <KeyRound :size="13.5" class="text-[var(--ui-text-secondary)]" />
                <span>更换 AT / 凭据</span>
              </span>
            </button>

            <div class="my-1 border-t border-[var(--ui-line)]/80" />

            <button
              v-if="envStatus?.isPaused || activeDot.isPaused"
              type="button"
              class="flex w-full items-center gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-success)] hover:bg-[var(--ui-surface-hover)]"
              @mouseenter="dotSubmenu = null"
              @click="handleDotRuntimeAction('resume')"
            >
              <Play :size="13.5" />
              <span>恢复运行</span>
            </button>
            <button
              v-else
              type="button"
              class="flex w-full items-center gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-text)] hover:bg-[var(--ui-surface-hover)]"
              @mouseenter="dotSubmenu = null"
              @click="handleDotRuntimeAction('pause')"
            >
              <Pause :size="13.5" class="text-[var(--ui-warning)]" />
              <span>暂停运行</span>
            </button>
            <button
              type="button"
              class="flex w-full items-center gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-text)] hover:bg-[var(--ui-surface-hover)]"
              @mouseenter="dotSubmenu = null"
              @click="handleDotRuntimeAction('wake')"
            >
              <RefreshCw :size="13.5" />
              <span>唤醒云端环境</span>
            </button>
            <button
              type="button"
              class="flex w-full items-center gap-2 rounded-xl px-2.5 py-2 text-left text-[var(--ui-danger)] hover:bg-[var(--ui-danger-soft)]"
              @mouseenter="dotSubmenu = null"
              @click="handleDotRuntimeAction('reboot')"
            >
              <RotateCcw :size="13.5" />
              <span>重启云端环境</span>
            </button>
          </div>
        </div>
      </div>

      <div class="flex shrink-0 flex-nowrap items-center gap-1.5">
        <button
          v-if="hasAccessToken"
          type="button"
          class="inline-flex h-7.5 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border px-2.5 text-[11px] transition"
          :class="
            showStarredOnly
              ? 'border-[var(--ui-warning)] bg-[var(--ui-warning-soft)] text-[var(--ui-warning)]'
              : 'border-[var(--ui-line)] bg-[var(--ui-surface)] text-[var(--ui-text-secondary)] hover:text-[var(--ui-text)]'
          "
          title="筛选仅看星标收藏的消息"
          @click="showStarredOnly = !showStarredOnly"
        >
          <Star :size="12" :fill="showStarredOnly ? 'currentColor' : 'none'" />
          <span>收藏{{ starredMessagesInRoom.length ? ` (${starredMessagesInRoom.length})` : "" }}</span>
        </button>
        <button
          v-if="hasAccessToken"
          type="button"
          class="ui-icon-button h-7.5 w-7.5 shrink-0"
          title="搜索当前对话消息 (Ctrl+F)"
          @click="roomSearchOpen ? closeRoomSearch() : openRoomSearch()"
        >
          <Search :size="13.5" />
        </button>
        <button
          v-if="hasAccessToken"
          type="button"
          class="ui-icon-button h-7.5 w-7.5 shrink-0"
          title="立即同步对话与插件"
          :disabled="!hasAccessToken"
          @click="loadRoomAndPlugins(false)"
        >
          <RefreshCw :size="13.5" :class="{ 'animate-spin': syncing }" />
        </button>
        <button
          v-if="hasAccessToken"
          type="button"
          class="inline-flex h-7.5 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full border px-2.5 text-xs transition"
          :class="
            drawerOpen
              ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]'
              : 'border-[var(--ui-line)] bg-[var(--ui-surface)] text-[var(--ui-text-secondary)] hover:text-[var(--ui-text)]'
          "
          title="展开/收起右侧面板（活动 / 文件 / 设置）"
          @click="drawerOpen ? (drawerOpen = false) : loadDrawerData(drawerTab)"
        >
          <PanelRightClose v-if="drawerOpen" :size="13.5" />
          <PanelRightOpen v-else :size="13.5" />
          <span>活动 / 文件</span>
          <span
            v-if="activityTopics.length"
            class="rounded-full bg-[var(--ui-surface-subtle)] px-1.5 text-[10px]"
          >
            {{ activityTopics.length }}
          </span>
        </button>
        <BaseButton v-if="!hasAccessToken" class="shrink-0 whitespace-nowrap" variant="secondary" size="sm" @click="emit('openAuth', account)">
          <KeyRound :size="13" />
          <span>导入 AT</span>
        </BaseButton>
      </div>
    </div>

    <!-- Main Body: Center Conversation Column + Optional Right Activity/Files/Customize Drawer -->
    <div class="flex min-h-0 flex-1">
      <div class="relative flex min-w-0 flex-1 flex-col">
        <!-- Ctrl+F In-Room Search Bar -->
        <div
          v-if="roomSearchOpen"
          class="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--ui-line)] bg-[#141824] px-4 py-1.5 text-xs"
        >
          <div class="flex min-w-0 flex-1 items-center gap-2">
            <Search :size="13.5" class="shrink-0 text-[var(--ui-accent)]" />
            <input
              ref="roomSearchInputRef"
              v-model="roomSearchQuery"
              type="text"
              placeholder="搜索已加载对话消息或附件名…（Enter 下一条，Esc 关闭）"
              class="min-w-0 flex-1 bg-transparent text-xs text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
              @keydown.enter.prevent="stepRoomSearch($event.shiftKey ? -1 : 1)"
              @keydown.escape.prevent="closeRoomSearch"
            />
          </div>
          <div class="flex shrink-0 items-center gap-1">
            <span class="mr-1 font-mono text-[11px] text-[var(--ui-text-muted)]">
              {{
                roomSearchQuery.trim()
                  ? matchedSearchMessages.length
                    ? `${roomSearchIdx + 1} / ${matchedSearchMessages.length}`
                    : "0 / 0"
                  : ""
              }}
            </span>
            <button
              type="button"
              class="ui-icon-button h-6 w-6"
              :disabled="!matchedSearchMessages.length"
              title="上一条匹配"
              @click="stepRoomSearch(-1)"
            >
              <ArrowUp :size="12.5" />
            </button>
            <button
              type="button"
              class="ui-icon-button h-6 w-6"
              :disabled="!matchedSearchMessages.length"
              title="下一条匹配"
              @click="stepRoomSearch(1)"
            >
              <ArrowDown :size="12.5" />
            </button>
            <button type="button" class="ui-icon-button h-6 w-6" title="关闭搜索" @click="closeRoomSearch">
              <X :size="12.5" />
            </button>
          </div>
        </div>

        <!-- Message Stream Wrapper (anchors Left Minimap strictly within stream, never over composer) -->
        <div class="relative flex min-h-0 flex-1">
          <!-- Left-Edge Conversation Timeline Minimap + Hover Summary Card -->
          <DotMessageMinimap
            v-if="hasAccessToken && messages.length >= 2"
            :messages="messages"
            :active-message-id="activeVisibleMsgId"
            :dot-name="activeDot?.displayName || 'Dot'"
            :image-urls="imageDataUrls"
            :matched-message-ids="matchedSearchIdSet"
            @jump="jumpToMessage"
          />

          <!-- Synced Real Dot Conversation Stream -->
          <div
            ref="scrollRef"
            class="min-h-0 flex-1 overflow-y-auto py-4 pl-10 pr-6"
            @scroll="handleRoomStreamScroll"
          >
      <div
        v-if="!hasAccessToken"
        class="mx-auto mt-10 max-w-lg rounded-2xl border border-[var(--ui-line)] bg-[var(--ui-surface)] p-6 text-center"
      >
        <div class="mx-auto flex h-12 w-12 items-center justify-center rounded-2xl bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]">
          <KeyRound :size="22" />
        </div>
        <h2 class="mt-3 text-sm font-semibold text-[var(--ui-text)]">
          官方 Dot 真实对话同步 · 无需浏览器登录
        </h2>
        <p class="mt-1.5 text-xs leading-relaxed text-[var(--ui-text-muted)]">
          导入该账号的 Access Token (AT) 后，直接同步官方 <code class="font-mono">chatgpt.com/dots</code> 房间历史与实时回复；可一键安装官方 MCP 插件、发送 <strong class="text-[var(--ui-text-secondary)]">@插件</strong> 测试链接、粘贴图片与上传真实文件，所有记录与 ChatGPT 网页/手机端 1:1 双向同步。
        </p>
        <div class="mt-4 flex flex-wrap justify-center gap-2">
          <BaseButton variant="primary" size="sm" @click="emit('openAuth', account)">
            <KeyRound :size="13" />
            <span>粘贴 AT / Session JSON</span>
          </BaseButton>
          <BaseButton variant="secondary" size="sm" @click="handleImportLocalCodex">
            <Sparkles :size="13" />
            <span>一键导入本机 Codex 登录</span>
          </BaseButton>
        </div>
      </div>

      <div
        v-else-if="syncError && !messages.length"
        class="mx-auto mt-10 max-w-lg rounded-2xl border border-[var(--ui-danger)]/40 bg-[var(--ui-danger-soft)] p-5 text-center text-xs text-[var(--ui-danger)]"
      >
        <p>{{ syncError }}</p>
        <BaseButton class="mt-3" variant="secondary" size="sm" @click="loadRoomAndPlugins(false)">
          重试同步
        </BaseButton>
      </div>

      <div v-else class="mx-auto w-full max-w-[1360px] space-y-3.5">
        <!-- Load Earlier Messages Pagination Button -->
        <div v-if="messages.length >= 16 && hasMoreHistory" class="flex justify-center">
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-3.5 py-1 text-[11.5px] text-[var(--ui-text-secondary)] transition hover:border-[var(--ui-accent)] hover:text-[var(--ui-text)]"
            :disabled="loadingEarlier"
            @click="loadEarlierMessages"
          >
            <LoaderCircle v-if="loadingEarlier" :size="12" class="animate-spin text-[var(--ui-accent)]" />
            <History v-else :size="12" />
            <span>{{ loadingEarlier ? "正在加载更早消息…" : "加载更早消息" }}</span>
          </button>
        </div>
        <!-- Quick Onboarding Strip if no custom MCP installed yet -->
        <div
          v-if="customConnectors.length === 0 && activeDot"
          class="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-[var(--ui-accent)]/30 bg-[var(--ui-accent-soft)] px-4 py-2.5 text-xs"
        >
          <div class="min-w-0 flex-1">
            <strong class="text-[var(--ui-text)]">第 1 步：先给当前 Dot 账号安装 Coding Tools MCP 插件</strong>
            <p class="mt-0.5 text-[11px] text-[var(--ui-text-secondary)]">
              安装连接后，在下方输入 <code class="font-mono">@Coding Tools MCP</code> 测试连接即可像网页版 Dot 一样正常开发与同步对话。
            </p>
          </div>
          <BaseButton variant="primary" size="sm" @click="openPluginManager">
            <PlugZap :size="13" />
            <span>去安装插件</span>
          </BaseButton>
        </div>

        <div
          v-if="!messages.length && !syncing"
          class="py-12 text-center text-xs text-[var(--ui-text-muted)]"
        >
          已连接到官方 Dot 房间，暂无历史消息，直接在下方发送第一条消息即可同步。
        </div>

        <div
          v-for="msg in displayedMessages"
          :key="msg.id"
          :data-msg-id="msg.id"
          class="group flex flex-col"
          :class="msg.sender === 'user' ? 'items-end' : 'items-start'"
        >
          <div
            class="relative max-w-[88%] rounded-2xl border px-4 py-2.5 text-xs transition-shadow"
            :class="[
              msg.sender === 'user'
                ? 'border-[var(--ui-accent)]/30 bg-[var(--ui-accent-soft)] text-[var(--ui-text)]'
                : 'border-[var(--ui-line)] bg-[var(--ui-surface)] text-[var(--ui-text)]',
              highlightedMsgId === msg.id
                ? 'ring-2 ring-[var(--ui-accent)] shadow-lg'
                : matchedSearchIdSet.has(msg.id)
                  ? 'ring-1 ring-[var(--ui-warning)]/70'
                  : '',
            ]"
          >
            <div class="mb-1 flex items-center justify-between gap-3 text-[10.5px] text-[var(--ui-text-muted)]">
              <span class="inline-flex items-center gap-1 font-medium">
                <Bot v-if="msg.sender !== 'user'" :size="12" class="text-[var(--ui-accent)]" />
                <span>{{ msg.sender === "user" ? "我" : activeDot?.displayName || "Dot" }}</span>
              </span>
              <div class="flex items-center gap-1.5">
                <span>{{ formatTime(msg.createdAt) }}</span>
                <button
                  type="button"
                  class="transition"
                  :class="starredIdSet.has(msg.id) ? 'text-[var(--ui-warning)] opacity-100' : 'opacity-70 hover:text-[var(--ui-warning)] hover:opacity-100'"
                  :title="starredIdSet.has(msg.id) ? '取消星标收藏' : '星标收藏此消息'"
                  @click="toggleStarMessage(msg.id)"
                >
                  <Star :size="12" :fill="starredIdSet.has(msg.id) ? 'currentColor' : 'none'" />
                </button>
                <button
                  type="button"
                  class="opacity-70 hover:text-[var(--ui-accent)] hover:opacity-100"
                  title="表情回应"
                  @click="toggleReactionPicker(msg.id)"
                >
                  <SmilePlus :size="12" />
                </button>
                <button
                  type="button"
                  class="opacity-70 hover:text-[var(--ui-accent)] hover:opacity-100"
                  title="引用回复此消息"
                  @click="startReplyTo(msg)"
                >
                  <Reply :size="12" />
                </button>
                <button
                  v-if="msg.sender !== 'user' && msg.text"
                  type="button"
                  class="opacity-70 hover:text-[var(--ui-accent)] hover:opacity-100"
                  title="请另一号 Dot 交叉复核此回答"
                  @click="requestPeerReviewForMessage(msg)"
                >
                  <GitCompareArrows :size="12" />
                </button>
                <button
                  v-if="msg.text"
                  type="button"
                  class="transition"
                  :class="
                    speakingMessageId === msg.id
                      ? 'text-[var(--ui-accent)] opacity-100'
                      : 'opacity-70 hover:text-[var(--ui-accent)] hover:opacity-100'
                  "
                  :title="speakingMessageId === msg.id ? '停止朗读' : '语音朗读此消息（英语/中文自动选声）'"
                  @click="handleToggleSpeak(msg)"
                >
                  <VolumeX v-if="speakingMessageId === msg.id" :size="12" />
                  <Volume2 v-else :size="12" />
                </button>
                <button
                  v-if="msg.text"
                  type="button"
                  class="opacity-70 hover:text-[var(--ui-accent)] hover:opacity-100"
                  title="将此消息保存到本地项目工作区"
                  @click="openSaveToWorkspaceModal({ kind: 'message', msg })"
                >
                  <FolderInput :size="12" />
                </button>
                <button
                  type="button"
                  class="opacity-70 hover:opacity-100"
                  title="复制消息"
                  @click="copyText(msg.text)"
                >
                  <Copy :size="11" />
                </button>
              </div>
            </div>

            <!-- Official-style Emoji Reaction Bar + Expandable Searchable Picker -->
            <div
              v-if="reactionPickerForId === msg.id"
              class="fixed inset-0 z-20"
              @click="reactionPickerForId = null; reactionExpanded = false"
            />
            <div
              v-if="reactionPickerForId === msg.id"
              class="dot-solid-popover relative z-30 mb-2 rounded-2xl border border-[var(--ui-line-strong)] p-1.5 shadow-2xl"
            >
              <div v-if="!reactionExpanded" class="inline-flex items-center gap-1 px-1">
                <button
                  v-for="emoji in QUICK_REACTIONS"
                  :key="emoji"
                  type="button"
                  class="rounded-full px-1.5 py-0.5 text-base transition hover:scale-125 hover:bg-[var(--ui-surface-hover)]"
                  @click="handleMessageReaction(msg, emoji)"
                >
                  {{ emoji }}
                </button>
                <button
                  type="button"
                  class="ml-0.5 flex h-7 w-7 items-center justify-center rounded-full text-[var(--ui-text-muted)] transition hover:bg-[var(--ui-surface-hover)] hover:text-[var(--ui-text)]"
                  title="更多表情"
                  @click="reactionExpanded = true"
                >
                  <SmilePlus :size="14" />
                </button>
              </div>

              <div v-else class="w-72 p-1.5">
                <div class="mb-2 flex items-center gap-1.5">
                  <input
                    v-model="reactionSearch"
                    type="text"
                    placeholder="搜索表情 (如 笑 / ok / 火 / heart)…"
                    class="h-7.5 flex-1 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
                  />
                  <button
                    type="button"
                    class="ui-icon-button h-7 w-7"
                    @click="reactionExpanded = false"
                  >
                    <X :size="12" />
                  </button>
                </div>
                <div v-if="!reactionSearch.trim()" class="mb-2">
                  <p class="mb-1 text-[10.5px] font-medium text-[var(--ui-text-muted)]">常用推荐</p>
                  <div class="grid grid-cols-8 gap-0.5">
                    <button
                      v-for="emoji in SUGGESTED_REACTIONS"
                      :key="emoji"
                      type="button"
                      class="flex h-8 w-8 items-center justify-center rounded-lg text-base transition hover:bg-[var(--ui-surface-hover)]"
                      @click="handleMessageReaction(msg, emoji)"
                    >
                      {{ emoji }}
                    </button>
                  </div>
                </div>
                <p class="mb-1 text-[10.5px] font-medium text-[var(--ui-text-muted)]">全部表情</p>
                <div class="grid max-h-44 grid-cols-8 gap-0.5 overflow-y-auto">
                  <button
                    v-for="item in filteredEmojis"
                    :key="item.e"
                    type="button"
                    class="flex h-8 w-8 items-center justify-center rounded-lg text-base transition hover:bg-[var(--ui-surface-hover)]"
                    :title="item.k"
                    @click="handleMessageReaction(msg, item.e)"
                  >
                    {{ item.e }}
                  </button>
                </div>
              </div>
            </div>

            <!-- Quoted Reply Reference (click to jump & highlight original message) -->
            <button
              v-if="msg.replyToId"
              type="button"
              class="mb-2 block w-full cursor-pointer rounded-lg border-l-2 border-[var(--ui-accent)] bg-[var(--ui-surface-subtle)] px-2.5 py-1 text-left text-[11px] text-[var(--ui-text-muted)] transition hover:bg-[var(--ui-surface-hover)] hover:text-[var(--ui-text-secondary)]"
              title="点击跳转到被引用的原消息"
              @click="jumpToMessage(msg.replyToId)"
            >
              回复：{{ replyPreviewText(msg.replyToId) }}
            </button>

            <div v-if="msg.attachments.length" class="mb-2 flex flex-wrap items-start gap-2">
              <template v-for="att in msg.attachments" :key="att.fileId || att.name">
                <button
                  v-if="isImageAttachment(att) && imageUrlFor(att)"
                  type="button"
                  class="group overflow-hidden rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] transition hover:border-[var(--ui-accent)]"
                  :title="`点击查看大图：${att.name}`"
                  @click="lightboxImage = { src: imageUrlFor(att)!, name: att.name }"
                >
                  <img
                    :src="imageUrlFor(att)!"
                    :alt="att.name"
                    class="block max-h-72 max-w-[min(100%,520px)] object-contain"
                  />
                </button>
                <button
                  v-else
                  type="button"
                  class="inline-flex items-center gap-1.5 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 py-1 text-[11px] text-[var(--ui-text-secondary)] transition hover:border-[var(--ui-accent)] hover:text-[var(--ui-text)]"
                  :title="`点击在右侧预览「${att.name}」`"
                  @click="openChatAttachmentInPreview(att)"
                >
                  <LoaderCircle v-if="isImageLoading(att)" :size="11.5" class="animate-spin text-[var(--ui-accent)]" />
                  <ImagePlus v-else-if="isImageAttachment(att)" :size="11.5" class="text-[var(--ui-accent)]" />
                  <FileCode2 v-else :size="11.5" />
                  <span>{{ att.name }}</span>
                </button>
              </template>
            </div>

            <div
              v-if="msg.text"
              class="dot-md break-words text-[13px] leading-relaxed"
              v-html="renderDotMarkdown(msg.text)"
            />

            <!-- Interactive Option Picker Cards (official message_metadata.option_picker) -->
            <div v-if="msg.optionPicker && msg.optionPicker.options.length" class="mt-2.5 space-y-1.5">
              <button
                v-for="(opt, idx) in msg.optionPicker.options"
                :key="`${msg.id}:opt:${idx}`"
                type="button"
                :disabled="sending || msg.optionPicker.selected !== null"
                class="flex w-full items-center justify-between gap-3 rounded-xl border px-3 py-2 text-left text-xs transition"
                :class="
                  msg.optionPicker.selected === idx
                    ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] font-semibold text-[var(--ui-text)]'
                    : msg.optionPicker.selected !== null
                      ? 'cursor-default border-[var(--ui-line)] bg-[var(--ui-surface-subtle)]/50 text-[var(--ui-text-muted)] opacity-65'
                      : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] text-[var(--ui-text)] hover:border-[var(--ui-accent)] hover:bg-[var(--ui-surface-hover)]'
                "
                @click="handleSelectOptionCard(msg, idx, opt)"
              >
                <span class="min-w-0 flex-1 break-words">{{ opt }}</span>
                <span
                  class="flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full px-1.5 font-mono text-[10.5px]"
                  :class="
                    msg.optionPicker.selected === idx
                      ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]'
                      : 'bg-[var(--ui-surface)] text-[var(--ui-text-muted)]'
                  "
                >
                  <CheckCircle2 v-if="msg.optionPicker.selected === idx" :size="12" />
                  <span v-else>{{ idx + 1 }}</span>
                </span>
              </button>
            </div>

            <!-- Synced Reactions Chips -->
            <div v-if="msg.reactions.length" class="mt-2 flex flex-wrap gap-1">
              <button
                v-for="r in msg.reactions"
                :key="r.emoji"
                type="button"
                class="inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-xs transition"
                :class="
                  r.reacted
                    ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] text-[var(--ui-text)]'
                    : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)]'
                "
                :title="r.reacted ? '点击取消该表情回应' : '点击回应此表情'"
                @click="handleMessageReaction(msg, r.emoji)"
              >
                <span class="text-sm leading-none">{{ r.emoji }}</span>
                <span v-if="r.count > 1" class="text-[10.5px]">{{ r.count }}</span>
              </button>
            </div>
          </div>
        </div>

        <div
          v-if="waitingReply"
          class="inline-flex items-center gap-2 rounded-full border border-[var(--ui-accent)]/35 bg-[var(--ui-surface)] px-3.5 py-1.5 text-xs text-[var(--ui-accent)]"
        >
          <LoaderCircle :size="13" class="animate-spin" />
          <span>已同步到官方 Dot，正在等待 Dot 回复…</span>
        </div>

        <!-- Multi-Dot Collaborative Dispatch Reply Cards -->
        <div
          v-for="card in collabDispatches"
          :key="card.dispatchId"
          class="rounded-2xl border border-[var(--ui-accent)]/40 bg-[var(--ui-surface)] p-3.5 text-xs"
        >
          <div class="mb-2.5 flex items-center justify-between gap-2 border-b border-[var(--ui-line)] pb-2">
            <div class="flex min-w-0 items-center gap-2">
              <Sparkles :size="13.5" class="shrink-0 text-[var(--ui-accent)]" />
              <strong class="truncate text-[var(--ui-text)]">多 Dot 协同派发结果</strong>
              <span class="text-[10.5px] text-[var(--ui-text-muted)]">{{ card.createdAt }}</span>
            </div>
            <button
              type="button"
              class="ui-icon-button h-6 w-6"
              title="关闭此协同卡片"
              @click="collabDispatches = collabDispatches.filter((c) => c.dispatchId !== card.dispatchId)"
            >
              <X :size="12" />
            </button>
          </div>
          <p class="mb-3 truncate rounded-lg bg-[var(--ui-surface-subtle)] px-2.5 py-1.5 text-[11px] text-[var(--ui-text-secondary)]">
            任务：{{ card.prompt }}
          </p>
          <div class="grid gap-2.5" :class="card.outcomes.length > 1 ? 'md:grid-cols-2' : 'grid-cols-1'">
            <div
              v-for="out in card.outcomes"
              :key="out.accountId"
              class="flex flex-col rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3"
            >
              <div class="mb-2 flex items-center justify-between gap-2">
                <div class="flex min-w-0 items-center gap-1.5">
                  <Bot :size="13" class="shrink-0 text-[var(--ui-accent)]" />
                  <strong class="truncate text-xs text-[var(--ui-text)]">{{ out.name }}</strong>
                  <span
                    v-if="out.status === 'sending' || out.status === 'waiting'"
                    class="inline-flex items-center gap-1 rounded-full bg-[var(--ui-accent-soft)] px-2 py-0.5 text-[10px] text-[var(--ui-accent)]"
                  >
                    <LoaderCircle :size="10" class="animate-spin" />
                    {{ out.status === "sending" ? "派发中" : "等待回复…" }}
                  </span>
                  <span
                    v-else-if="out.status === 'done'"
                    class="rounded-full bg-[var(--ui-success-soft)] px-2 py-0.5 text-[10px] text-[var(--ui-success)]"
                  >
                    已完成
                  </span>
                  <span
                    v-else
                    class="rounded-full bg-[var(--ui-danger-soft)] px-2 py-0.5 text-[10px] text-[var(--ui-danger)]"
                  >
                    失败
                  </span>
                </div>
                <div class="flex shrink-0 items-center gap-1">
                  <button
                    v-if="out.replyText"
                    type="button"
                    class="ui-icon-button h-6 w-6"
                    title="复制该 Dot 回复"
                    @click="copyText(out.replyText)"
                  >
                    <Copy :size="11.5" />
                  </button>
                  <button
                    v-if="out.accountId !== account.id"
                    type="button"
                    class="rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 py-0.5 text-[10.5px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-accent)] hover:text-[var(--ui-text)]"
                    @click="emit('selectAccount', out.accountId)"
                  >
                    切到此号
                  </button>
                </div>
              </div>
              <p v-if="out.error" class="text-[11px] text-[var(--ui-danger)]">{{ out.error }}</p>
              <div
                v-else-if="out.replyText"
                class="dot-md max-h-60 overflow-y-auto break-words text-xs leading-relaxed"
                v-html="renderDotMarkdown(out.replyText)"
              />
              <p v-else class="text-[11px] text-[var(--ui-text-muted)]">等待该 Dot 房间返回消息…</p>
              <div v-if="out.replyText && out.accountId !== account.id" class="mt-2 flex justify-end border-t border-[var(--ui-line)]/60 pt-1.5">
                <button
                  type="button"
                  class="text-[11px] font-medium text-[var(--ui-accent)] hover:underline"
                  @click="forwardOutcomeToCurrentDot(out)"
                >
                  转发给当前 Dot 汇总 →
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
        </div>

    <!-- Official Dot Room Composer (@插件 + Ctrl+V Paste Image + Real File Upload) -->
    <div class="shrink-0 border-t border-[var(--ui-line)] bg-[var(--ui-surface)] py-3 pl-10 pr-6">
      <div
        class="relative mx-auto w-full max-w-[1360px] rounded-2xl border bg-[var(--ui-surface-subtle)] p-2.5 transition"
        :class="dragOver ? 'border-[var(--ui-accent)] ring-2 ring-[var(--ui-accent)]/30' : 'border-[var(--ui-line)] focus-within:border-[var(--ui-accent)]'"
        @dragover.prevent="dragOver = true"
        @dragleave="dragOver = false"
        @drop.prevent="handleDrop"
      >
        <!-- @ Official Installed Plugins Autocomplete -->
        <div
          v-if="mentionPopupOpen"
          ref="mentionPopupRef"
          class="dot-solid-popover absolute bottom-full left-0 right-0 z-30 mb-2 max-h-60 overflow-y-auto rounded-2xl border border-[var(--ui-line-strong)] p-1.5 shadow-2xl"
        >
          <div class="flex items-center justify-between px-2.5 py-1">
            <span class="text-[10.5px] font-medium text-[var(--ui-text-muted)]">
              协同其他 Dot 或插入 @官方插件（↑↓ 选择，Enter 确认）
            </span>
            <button
              type="button"
              class="text-[11px] font-medium text-[var(--ui-accent)] hover:underline"
              @click="mentionPopupOpen = false; openPluginManager()"
            >
              + 安装新 MCP 插件
            </button>
          </div>
          <div v-if="!unifiedAtOptions.length" class="px-3 py-2 text-xs text-[var(--ui-text-muted)]">
            未找到匹配的 Dot 账号或插件。
          </div>
          <button
            v-for="(opt, idx) in unifiedAtOptions"
            :key="opt.key"
            type="button"
            class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-xs transition"
            :class="idx === mentionActiveIdx ? 'bg-[var(--ui-accent-soft)] text-[var(--ui-text)]' : 'hover:bg-[var(--ui-surface-hover)]'"
            @click="pickAtOption(opt)"
          >
            <Sparkles v-if="opt.kind === 'all_dots'" :size="14" class="shrink-0 text-[var(--ui-accent)]" />
            <Bot v-else-if="opt.kind === 'dot'" :size="14" class="shrink-0" :class="opt.ready ? 'text-[var(--ui-success)]' : 'text-[var(--ui-text-muted)]'" />
            <PlugZap v-else :size="14" class="shrink-0" :class="opt.conn.isCustomMcp ? 'text-[var(--ui-success)]' : 'text-[var(--ui-accent)]'" />
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-1.5">
                <span class="truncate font-medium text-[var(--ui-text)]">@{{ opt.label }}</span>
                <span
                  v-if="opt.kind === 'all_dots'"
                  class="rounded-full bg-[var(--ui-accent-soft)] px-1.5 py-0.5 text-[10px] text-[var(--ui-accent)]"
                >
                  全员并行
                </span>
                <span
                  v-else-if="opt.kind === 'dot'"
                  class="rounded-full px-1.5 py-0.5 text-[10px]"
                  :class="opt.ready ? 'bg-[var(--ui-success-soft)] text-[var(--ui-success)]' : 'bg-[var(--ui-surface-subtle)] text-[var(--ui-text-muted)]'"
                >
                  {{ opt.ready ? "协同 Dot" : "未导入 AT" }}
                </span>
                <span
                  v-else-if="opt.conn.isCustomMcp"
                  class="rounded-full bg-[var(--ui-success-soft)] px-1.5 py-0.5 text-[10px] text-[var(--ui-success)]"
                >
                  自定义 MCP
                </span>
              </div>
              <p v-if="opt.subtitle" class="truncate text-[11px] text-[var(--ui-text-muted)]">
                {{ opt.subtitle }}
              </p>
            </div>
          </button>
        </div>

        <!-- / Slash Prompt Templates Autocomplete -->
        <div
          v-if="slashPopupOpen"
          ref="slashPopupRef"
          class="dot-solid-popover absolute bottom-full left-0 right-0 z-30 mb-2 max-h-64 overflow-y-auto rounded-2xl border border-[var(--ui-line-strong)] p-1.5 shadow-2xl"
        >
          <div class="flex items-center justify-between px-2.5 py-1">
            <span class="text-[10.5px] font-medium text-[var(--ui-text-muted)]">
              快捷指令模板（↑↓ 选择，Enter 插入）
            </span>
            <button
              type="button"
              class="text-[11px] font-medium text-[var(--ui-accent)] hover:underline"
              @click="slashPopupOpen = false; slashModalOpen = true"
            >
              + 管理模板
            </button>
          </div>
          <div v-if="!filteredSlashTemplates.length" class="px-3 py-2 text-xs text-[var(--ui-text-muted)]">
            没有匹配的快捷指令，可点击右上角自定义。
          </div>
          <button
            v-for="(tpl, idx) in filteredSlashTemplates"
            :key="tpl.id"
            type="button"
            class="flex w-full items-start gap-2.5 rounded-xl px-2.5 py-2 text-left text-xs transition"
            :class="idx === slashActiveIdx ? 'bg-[var(--ui-accent-soft)] text-[var(--ui-text)]' : 'hover:bg-[var(--ui-surface-hover)]'"
            @click="pickSlashTemplate(tpl)"
          >
            <span class="shrink-0 rounded-md bg-[var(--ui-surface-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--ui-accent)]">
              /{{ tpl.command }}
            </span>
            <div class="min-w-0 flex-1">
              <p class="truncate font-medium text-[var(--ui-text)]">{{ tpl.title }}</p>
              <p class="truncate text-[11px] text-[var(--ui-text-muted)]">{{ tpl.prompt }}</p>
            </div>
          </button>
        </div>

        <!-- Selected Peer Dot Collaboration Targets -->
        <div
          v-if="replyingTo"
          class="mb-2 flex items-center justify-between gap-2 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface)] px-3 py-1.5 text-[11px] text-[var(--ui-text-secondary)]"
        >
          <div class="flex min-w-0 items-center gap-1.5">
            <Reply :size="12" class="shrink-0 text-[var(--ui-accent)]" />
            <span class="shrink-0 font-medium text-[var(--ui-text)]">引用回复：</span>
            <span class="truncate">{{ replyingTo.text || "（附件消息）" }}</span>
          </div>
          <button type="button" class="hover:text-[var(--ui-danger)]" @click="replyingTo = null">
            <X :size="12" />
          </button>
        </div>

        <div
          v-if="selectedDelegatedAccounts.length > 0"
          class="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--ui-accent)]/35 bg-[var(--ui-accent-soft)] px-2.5 py-1.5 text-[11px]"
        >
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="font-medium text-[var(--ui-text)]">协同指派：</span>
            <span
              v-for="acc in selectedDelegatedAccounts"
              :key="acc.id"
              class="inline-flex items-center gap-1 rounded-full bg-[var(--ui-surface)] px-2 py-0.5 font-medium text-[var(--ui-accent)]"
            >
              <Bot :size="11" />
              <span>@{{ acc.name }}</span>
              <button type="button" class="hover:text-[var(--ui-danger)]" @click="removeDelegatedDot(acc.id)">
                <X :size="10.5" />
              </button>
            </span>
          </div>
          <label class="inline-flex cursor-pointer items-center gap-1.5 text-[11px] text-[var(--ui-text-secondary)]">
            <input v-model="includeCurrentDot" type="checkbox" />
            <span>同时发给当前 Dot（并行对比）</span>
          </label>
        </div>

        <!-- Pending File / Image Attachments -->
        <!-- Auto-detected Subagent Sessions Quick Switch Bar (!ls / !@session_id) -->
        <div
          v-if="hasAccessToken && detectedSubagents.length > 0"
          class="mb-2 flex flex-wrap items-center gap-1.5 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 py-1.5 text-[11px]"
        >
          <button
            type="button"
            class="inline-flex h-5.5 shrink-0 items-center gap-1 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2 font-mono text-[10.5px] text-[var(--ui-text-secondary)] transition hover:border-[var(--ui-accent)] hover:text-[var(--ui-accent)]"
            title="向 Dot 发送 !ls 刷新历史主力子代理标识列表"
            :disabled="sending"
            @click="quickSendRouterLs"
          >
            !ls
          </button>
          <span class="text-[10.5px] text-[var(--ui-text-muted)]">续聊子代理：</span>
          <button
            v-for="sub in detectedSubagents.slice(0, 8)"
            :key="sub.id"
            type="button"
            class="inline-flex h-5.5 max-w-[220px] items-center gap-1 rounded-full border px-2 text-[10.5px] transition"
            :class="
              activeDraftSubagentId === sub.id
                ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] font-medium text-[var(--ui-accent)]'
                : sub.isDefault
                  ? 'border-[var(--ui-success)]/45 bg-[var(--ui-success-soft)] text-[var(--ui-success)] hover:border-[var(--ui-accent)]'
                  : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]'
            "
            :title="`点击填入 !@${sub.id} 续聊${sub.topic ? ` · ${sub.topic}` : ''}${sub.model ? ` · ${sub.model}` : ''}${sub.effort ? ` (${sub.effort})` : ''}`"
            @click="toggleSubagentResumePrefix(sub.id)"
          >
            <span class="truncate font-mono">!@{{ sub.id }}</span>
            <span v-if="sub.topic" class="max-w-[76px] truncate opacity-80">{{ sub.topic }}</span>
            <span v-else-if="sub.effort" class="shrink-0 opacity-75">{{ sub.effort }}</span>
          </button>
        </div>

        <div
          v-if="voiceRecording || voiceTranscribing"
          class="mb-2 flex items-center justify-between gap-2 rounded-xl border border-[var(--ui-danger)]/40 bg-[var(--ui-danger-soft)] px-3 py-1.5 text-xs"
        >
          <div class="flex items-center gap-2 text-[var(--ui-text)]">
            <span
              v-if="voiceRecording"
              class="inline-block h-2.5 w-2.5 animate-pulse rounded-full bg-[var(--ui-danger)]"
            />
            <LoaderCircle v-else :size="13" class="animate-spin text-[var(--ui-accent)]" />
            <span class="font-medium">
              {{ voiceRecording ? `正在录音 ${formatVoiceTimer(voiceSeconds)}` : "正在通过官方 Whisper 识别语音…" }}
            </span>
          </div>
          <div v-if="voiceRecording" class="flex items-center gap-1.5">
            <label class="inline-flex cursor-pointer items-center gap-1 text-[11px] text-[var(--ui-text-secondary)]">
              <input v-model="voiceAutoSend" type="checkbox" />
              <span>转写后自动发送</span>
            </label>
            <button
              type="button"
              class="rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 py-0.5 text-[11px] text-[var(--ui-text-secondary)] hover:text-[var(--ui-text)]"
              @click="cancelVoiceDictation"
            >
              取消
            </button>
            <button
              type="button"
              class="rounded-full bg-[var(--ui-solid-accent)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--ui-on-accent)] hover:opacity-90"
              @click="stopAndTranscribeVoice"
            >
              完成转写
            </button>
          </div>
        </div>

        <div v-if="pendingUploads.length" class="mb-2 flex flex-wrap items-center gap-2">
          <div
            v-for="(item, idx) in pendingUploads"
            :key="`${item.name}-${idx}`"
            class="group relative inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface)] p-1.5 pr-6 text-[11px] text-[var(--ui-text-secondary)] transition hover:border-[var(--ui-accent)] hover:text-[var(--ui-text)]"
            :title="`点击预览：${item.name}`"
            @click="previewPendingUpload(item)"
          >
            <img
              v-if="item.previewUrl"
              :src="item.previewUrl"
              :alt="item.name"
              class="h-10 w-10 rounded-lg object-cover"
            />
            <FileCode2 v-else :size="15" class="text-[var(--ui-accent)]" />
            <span class="max-w-[140px] truncate">{{ item.name }}</span>
            <button
              v-if="item.previewUrl"
              type="button"
              class="rounded-full p-0.5 text-[var(--ui-text-muted)] hover:text-[var(--ui-accent)]"
              title="裁剪与红框标注此图"
              @click.stop="openAnnotatorForPending(idx)"
            >
              <Pencil :size="11" />
            </button>
            <button
              type="button"
              class="absolute right-1.5 top-1.5 rounded-full p-0.5 hover:text-[var(--ui-danger)]"
              title="移除此附件"
              @click.stop="pendingUploads.splice(idx, 1)"
            >
              <X :size="11" />
            </button>
          </div>
        </div>

        <textarea
          ref="textareaRef"
          v-model="draftText"
          rows="2"
          placeholder="给官方 Dot 发消息…（输入 / 用快捷模板，输入 @ 指派其他 Dot 或调用插件，Ctrl+V 贴图）"
          class="w-full resize-none bg-transparent px-1.5 py-1 text-xs leading-relaxed text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
          @input="handleComposerInput"
          @keydown="handleComposerKeydown"
          @paste="handlePaste"
        />

        <div class="mt-1.5 flex flex-wrap items-center justify-between gap-1.5">
          <div class="flex flex-wrap items-center gap-1">
            <input ref="fileInputRef" type="file" multiple class="hidden" @change="handleFileInput" />
            <button
              ref="atTriggerBtnRef"
              type="button"
              class="inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 text-[11px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
              title="指派给其他 @Dot 账号，或插入 @官方插件"
              @click="triggerAtMenu"
            >
              <AtSign :size="12" />
              <span>@Dot</span>
            </button>
            <button
              ref="slashTriggerBtnRef"
              type="button"
              class="inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 text-[11px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
              title="插入或管理 / 快捷指令模板"
              @click="triggerSlashMenu"
            >
              <Slash :size="11.5" />
              <span>模板</span>
            </button>
            <button
              type="button"
              class="inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 text-[11px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
              title="上传文件或图片到官方 Dot 房间（支持 Ctrl+V 粘贴截图与拖拽）"
              @click="fileInputRef?.click()"
            >
              <Paperclip :size="12" />
              <span>附件</span>
            </button>
            <button
              type="button"
              class="inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 text-[11px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
              :disabled="capturingScreenshot"
              title="一键截取桌面并框选红框/箭头标注直发 Dot (Alt+Shift+S)"
              @click="handleCaptureScreenshot"
            >
              <LoaderCircle v-if="capturingScreenshot" :size="12" class="animate-spin text-[var(--ui-accent)]" />
              <Camera v-else :size="12" />
              <span>截屏</span>
            </button>
            <button
              type="button"
              class="inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 text-[11px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
              title="直接从本地已连接的 Coding Tools 工作区挑选代码或文档附给 Dot"
              @click="openAttachWorkspaceFileModal"
            >
              <FolderPlus :size="12" />
              <span>工作区</span>
            </button>
            <button
              type="button"
              class="inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 text-[11px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
              title="安装或管理官方 MCP 插件"
              @click="openPluginManager"
            >
              <PlugZap :size="12" />
              <span>插件</span>
            </button>
          </div>

          <div class="ml-auto flex shrink-0 items-center gap-1.5">
            <button
              v-if="hasAccessToken"
              type="button"
              class="inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border px-2.5 text-[11px] transition"
              :class="
                voiceRecording
                  ? 'border-[var(--ui-danger)] bg-[var(--ui-danger-soft)] text-[var(--ui-danger)]'
                  : 'border-[var(--ui-line)] bg-[var(--ui-surface)] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]'
              "
              :disabled="voiceTranscribing"
              :title="voiceRecording ? '点击结束录音并转写文字' : '语音输入（支持按住 Alt+V 说话松开转写，免本地模型）'"
              @click="voiceRecording ? stopAndTranscribeVoice() : startVoiceDictation()"
            >
              <LoaderCircle v-if="voiceTranscribing" :size="12" class="animate-spin text-[var(--ui-accent)]" />
              <Mic v-else :size="12" />
              <span>{{ voiceRecording ? "停止转写" : voiceTranscribing ? "转写中" : "语音" }}</span>
            </button>
            <BaseButton v-if="waitingReply" class="shrink-0 whitespace-nowrap" variant="secondary" size="sm" @click="handleStopWatch">
              <Square :size="12" />
              <span>停止等待</span>
            </BaseButton>
            <BaseButton
              class="shrink-0 whitespace-nowrap"
              variant="primary"
              size="sm"
              :busy="sending"
              :disabled="selectedDelegatedAccounts.length === 0 && (!hasAccessToken || !activeRoomId)"
              @click="submitRoomMessage"
            >
              <Send :size="12.5" />
              <span>{{ selectedDelegatedAccounts.length > 0 ? "并发派发" : "发送" }}</span>
            </BaseButton>
          </div>
        </div>
      </div>
    </div>
      </div>

      <DotRightDrawer
        :open="drawerOpen && hasAccessToken"
        :drawer-tab="drawerTab"
        :narrow="rightPaneOpen"
        :account-id="account.id"
        :account-name="account.name"
        :active-dot="activeDot"
        :env-status="envStatus"
        :activity-topics="activityTopics"
        :activity-loading="activityLoading"
        :automations="automations"
        :automations-loading="automationsLoading"
        :library-files="libraryFiles"
        :library-files-loading="libraryFilesLoading"
        :custom-connector-count="customConnectors.length"
        :preview-file-id="previewFile?.id ?? null"
        :cloud-browser-open="cloudBrowserOpen"
        :downloading-file-id="downloadingFileId"
        :ws-preview-rel-path="wsPreviewTarget?.relativePath ?? null"
        @close="drawerOpen = false"
        @select-tab="loadDrawerData"
        @update:activity-topics="activityTopics = $event"
        @update:automations="automations = $event"
        @follow-up-topic="followUpTopicInComposer"
        @seed-new-automation="seedNewAutomationPrompt"
        @open-file-preview="openFilePreview"
        @download-library-file="handleDownloadLibraryFile"
        @open-cloud-browser="openCloudBrowserPane"
        @open-instructions="openInstructionsModal"
        @open-plugin-manager="openPluginManager"
        @open-workspace-preview="openWorkspaceChangePreview"
        @attach-workspace-file="attachWorkspaceRelPath"
      />

      <!-- Split-Pane PDF / Image / Text File Preview + Ask for changes -->
      <DotFilePreviewPane
        v-if="previewFile && hasAccessToken"
        :account-id="account.id"
        :file="previewFile"
        :all-files="libraryFiles"
        :downloading="downloadingFileId === previewFile.id"
        :sending-change="sendingFileChange"
        @close="closeFilePreview"
        @select-file="openFilePreview"
        @download="handleDownloadLibraryFile"
        @save-to-workspace="(f) => openSaveToWorkspaceModal({ kind: 'library', file: f })"
        @ask-changes="handleAskForFileChanges"
      />

      <!-- Split-Pane Native AT-only WebRTC Cloud Browser (no web login required) -->
      <DotCloudBrowserPane
        v-else-if="cloudBrowserOpen && hasAccessToken && activeDot"
        :account-id="account.id"
        :dot-id="activeDot.id"
        :dot-name="activeDot.displayName || account.name"
        @close="closeCloudBrowserPane"
      />

      <!-- Feature 4: Split-Pane Local Workspace Diff & Live HTML/Markdown Preview -->
      <DotWorkspacePreviewPane
        v-else-if="wsPreviewTarget"
        :workspace-path="wsPreviewTarget.workspacePath"
        :relative-path="wsPreviewTarget.relativePath"
        @close="wsPreviewTarget = null"
        @attach-file="attachWorkspaceRelPath"
      />
    </div>

    <DotPluginManagerModal
      :open="pluginModalOpen"
      :account-id="account.id"
      :account-name="account.name"
      :public-mcp-url="publicMcpUrl"
      :connectors="connectors"
      :auto-sync-tunnel-enabled="autoSyncTunnelEnabled"
      :batch-syncing-tunnel="batchSyncingTunnel"
      :rebinding-connector-id="rebindingConnectorId"
      @close="pluginModalOpen = false"
      @update:connectors="connectors = $event"
      @update:auto-sync-tunnel-enabled="autoSyncTunnelEnabled = $event"
      @sync-all-tunnels="syncTunnelAcrossAllAccounts(false)"
      @rebind-connector="rebindConnectorToLiveTunnel"
      @test-connector="testConnectorInDot"
    />

    <DotInstructionsModal
      :open="instrModalOpen"
      :account-id="account.id"
      :dot-id="activeDot?.id ?? null"
      :dot-label="activeDot?.displayName || account.name"
      :presets="presets"
      @close="instrModalOpen = false"
    />

    <!-- Fullscreen Image Lightbox -->
    <!-- Feature 3: Desktop Screenshot Crop & Red-Box/Arrow Annotator Modal -->
    <DotScreenshotAnnotatorModal
      :open="annotatorState !== null"
      :image-src="annotatorState?.src ?? ''"
      :file-name="annotatorState?.name ?? 'screenshot.png'"
      @close="annotatorState = null"
      @confirm="handleAnnotatorConfirm"
    />

    <!-- Pending Text/Code Attachment Quick Preview Modal -->
    <ModalDialog
      :open="pendingTextPreview !== null"
      :title="`附件预览 · ${pendingTextPreview?.name ?? ''}`"
      @close="pendingTextPreview = null"
    >
      <pre class="max-h-[65vh] overflow-auto whitespace-pre-wrap break-words rounded-xl border border-[var(--ui-line)] bg-[#0c0f17] p-3 font-mono text-xs leading-relaxed text-[var(--ui-text)]">{{ pendingTextPreview?.content }}</pre>
    </ModalDialog>

    <DotWorkspaceAttachModal
      :open="attachWsModalOpen"
      @close="attachWsModalOpen = false"
      @attached="handleWorkspaceFileAttached"
    />

    <DotHandoffModal
      :open="handoffModalOpen"
      :source-account-id="account.id"
      :source-dot-label="activeDot?.displayName || account.name"
      :ready-other-accounts="readyOtherAccounts"
      :messages="messages"
      @close="handoffModalOpen = false"
      @switched="emit('selectAccount', $event)"
    />

    <DotSlashTemplatesModal
      :open="slashModalOpen"
      :templates="slashTemplates"
      @close="slashModalOpen = false"
      @update:templates="slashTemplates = $event"
    />

    <DotSaveToWorkspaceModal
      :open="saveWsModalOpen"
      :account-id="account.id"
      :source="saveWsSource"
      @close="saveWsModalOpen = false"
    />

    <ModalDialog
      :open="lightboxImage !== null"
      :title="lightboxImage?.name || '图片预览'"
      @close="lightboxImage = null"
    >
      <div v-if="lightboxImage" class="flex max-h-[75vh] items-center justify-center overflow-auto">
        <img
          :src="lightboxImage.src"
          :alt="lightboxImage.name"
          class="max-h-[72vh] max-w-full rounded-xl object-contain"
        />
      </div>
    </ModalDialog>
  </div>
</template>

<style scoped>
.dot-solid-popover {
  background-color: #161b26;
  background-color: color-mix(in srgb, var(--ui-canvas, #141824) 94%, var(--ui-text, #ffffff) 6%);
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.58), 0 0 0 1px rgba(255, 255, 255, 0.06) inset;
}
:global([data-theme="light"]) .dot-solid-popover {
  background-color: #ffffff;
  box-shadow: 0 16px 40px rgba(15, 23, 42, 0.16);
}
.dot-md :deep(.dot-md-p) {
  margin: 0.35rem 0;
}
.dot-md :deep(.dot-md-p:first-child) {
  margin-top: 0;
}
.dot-md :deep(.dot-md-p:last-child) {
  margin-bottom: 0;
}
.dot-md :deep(.dot-md-h1),
.dot-md :deep(.dot-md-h2),
.dot-md :deep(.dot-md-h3),
.dot-md :deep(.dot-md-h4) {
  font-weight: 650;
  margin: 0.7rem 0 0.35rem;
  color: var(--ui-text);
}
.dot-md :deep(.dot-md-h1) { font-size: 1.15rem; }
.dot-md :deep(.dot-md-h2) { font-size: 1.05rem; }
.dot-md :deep(.dot-md-h3) { font-size: 0.95rem; }
.dot-md :deep(.dot-md-ul),
.dot-md :deep(.dot-md-ol) {
  margin: 0.4rem 0;
  padding-left: 1.3rem;
}
.dot-md :deep(.dot-md-ul) { list-style: disc; }
.dot-md :deep(.dot-md-ol) { list-style: decimal; }
.dot-md :deep(li) { margin: 0.2rem 0; }
.dot-md :deep(.dot-md-quote) {
  margin: 0.45rem 0;
  padding: 0.35rem 0.75rem;
  border-left: 3px solid var(--ui-accent);
  background: var(--ui-surface-subtle);
  border-radius: 0 0.5rem 0.5rem 0;
  color: var(--ui-text-secondary);
}
.dot-md :deep(.dot-md-hr) {
  margin: 0.7rem 0;
  border: 0;
  border-top: 1px solid var(--ui-line);
}
.dot-md :deep(.dot-md-inline-code) {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 0.9em;
  padding: 0.1rem 0.35rem;
  border-radius: 0.35rem;
  background: var(--ui-surface-subtle);
  border: 1px solid var(--ui-line);
}
.dot-md :deep(.dot-md-code-block) {
  margin: 0.5rem 0;
  border-radius: 0.75rem;
  border: 1px solid var(--ui-line);
  background: var(--ui-bg);
  overflow: hidden;
}
.dot-md :deep(.dot-md-code-lang) {
  padding: 0.25rem 0.65rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 10.5px;
  color: var(--ui-text-muted);
  border-bottom: 1px solid var(--ui-line);
}
.dot-md :deep(.dot-md-code-block pre) {
  margin: 0;
  padding: 0.65rem 0.75rem;
  overflow-x: auto;
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 12px;
  line-height: 1.55;
}
.dot-md :deep(.dot-md-math-block) {
  margin: 0.55rem 0;
  padding: 0.4rem 0.5rem;
  overflow-x: auto;
  text-align: center;
}
.dot-md :deep(.dot-md-math-inline) {
  display: inline-block;
  vertical-align: baseline;
}
.dot-md :deep(.katex) {
  color: var(--ui-text);
  font-size: 1.04em;
}
.dot-md :deep(.katex-display) {
  margin: 0.2rem 0;
}
.dot-md :deep(.dot-md-link) {
  color: var(--ui-accent);
  text-decoration: underline;
}
.dot-md :deep(.dot-md-table-wrap) {
  margin: 0.5rem 0;
  overflow-x: auto;
}
.dot-md :deep(.dot-md-table) {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;
}
.dot-md :deep(.dot-md-table th),
.dot-md :deep(.dot-md-table td) {
  border: 1px solid var(--ui-line);
  padding: 0.35rem 0.55rem;
  text-align: left;
}
.dot-md :deep(.dot-md-table th) {
  background: var(--ui-surface-subtle);
  font-weight: 600;
}
</style>
