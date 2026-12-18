<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { onBeforeRouteLeave, useRouter } from "vue-router";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  Bot,
  ChevronLeft,
  ChevronRight,
  Copy,
  ExternalLink,
  Home,
  KeyRound,
  LoaderCircle,
  Monitor,
  MoonStar,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  SlidersHorizontal,
  Sparkles,
  Trash2,
} from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import CuaDriverPanel from "$src/components/settings/CuaDriverPanel.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import StatusPill from "$src/components/ui/StatusPill.vue";
import DotRoomSyncPanel from "$src/components/dot/DotRoomSyncPanel.vue";
import { getCuaDriverStatus, type CuaDriverStatusView } from "$lib/api/cua-driver";
import {
  deleteDotConnectorLink,
  importLocalCodexAuth,
  installDotMcpConnector,
  listDotConnectors,
  peekDotAccountsLatest,
  refreshDotAccountAt,
} from "$lib/api/dot-accounts";
import type { DotAccountView, DotPromptPreset, DotWebviewBounds } from "$lib/api/dot-accounts";
import { restartGlobalCloudflareTunnel } from "$lib/api/global-gateway";
import { getSharedSecret } from "$lib/api/secrets";
import { searchAllCachedMessages, type GlobalCachedSearchHit } from "$lib/dot/room-cache";
import { useDotAccounts } from "$lib/dot/use-dot-accounts";
import { showToast } from "$lib/stores/toast";

const router = useRouter();
const {
  accounts,
  presets,
  selectedId,
  selectedAccount,
  busy,
  publicMcpUrl,
  tunnelRunning,
  tunnelDetail,
  oauthPasscode,
  isQuickTunnel,
  refreshAccounts,
  refreshMcpContext,
  saveAccount,
  removeAccount,
  activateEmbedded,
  syncBounds,
  hideEmbedded,
  popout,
  hibernate,
  navigate,
  reload,
  importAuth,
  clearAuth,
} = useDotAccounts();

const viewportRef = ref<HTMLElement | null>(null);
const railCollapsed = ref(false);
const viewMode = ref<"sync" | "web">("sync");
const editorOpen = ref(false);
const editingId = ref<string | null>(null);
const formName = ref("");
const formDotUrl = ref("https://chatgpt.com/dots");
const formProxyUrl = ref("");
const formNotes = ref("");
const formError = ref("");

const promptModalOpen = ref(false);
const cuaModalOpen = ref(false);
const cuaStatus = ref<CuaDriverStatusView | null>(null);
const healingTunnel = ref(false);
const globalSearchOpen = ref(false);
const globalSearchQuery = ref("");
const globalSearchHits = ref<GlobalCachedSearchHit[]>([]);
const globalSearchBusy = ref(false);
const globalSearchInputRef = ref<HTMLInputElement | null>(null);
const pendingJumpMessageId = ref<string | null>(null);
const deleteTarget = ref<DotAccountView | null>(null);
const deleteClearProfile = ref(false);
const authTarget = ref<DotAccountView | null>(null);
const authInput = ref("");
const authError = ref("");

const anyLocalModalOpen = computed(
  () =>
    editorOpen.value ||
    promptModalOpen.value ||
    cuaModalOpen.value ||
    globalSearchOpen.value ||
    deleteTarget.value !== null ||
    authTarget.value !== null,
);

let resizeObserver: ResizeObserver | null = null;
let resizeTimer: number | null = null;
let mountInFlight = false;
let unlistenAccountsChanged: UnlistenFn | null = null;
let mcpRefreshTimer: number | null = null;
let unreadPollTimer: number | null = null;
const refreshingAtId = ref<string | null>(null);
const unreadCounts = ref<Record<string, number>>({});
const lastSeenMsgByAccount = new Map<string, string>();
let unreadBaselineReady = false;

function statusMeta(account: DotAccountView): { pill: string; label: string } {
  if (account.status === "popout") {
    return { pill: "info", label: "独立窗口" };
  }
  if (viewMode.value === "sync") {
    const hasAt = account.authKind === "access_token" || account.authKind === "session+at";
    if (!hasAt) return { pill: "stopped", label: "未导入 AT" };
    if (account.id === selectedId.value) return { pill: "running", label: "已同步" };
    return { pill: "success", label: "已就绪" };
  }
  switch (account.status) {
    case "active":
      return { pill: "running", label: "当前在线" };
    case "background":
      return { pill: "warning", label: "后台保活" };
    default:
      return { pill: "stopped", label: "已休眠" };
  }
}

function measureViewportBounds(): DotWebviewBounds | null {
  const el = viewportRef.value;
  if (!el) return null;
  const rect = el.getBoundingClientRect();
  if (rect.width < 120 || rect.height < 120) return null;
  return {
    x: Math.round(rect.left),
    y: Math.round(rect.top),
    width: Math.round(rect.width),
    height: Math.round(rect.height),
  };
}

async function mountOrShowSelected() {
  if (viewMode.value !== "web") {
    await hideEmbedded().catch(() => {});
    return;
  }
  if (anyLocalModalOpen.value || mountInFlight) return;
  const account = selectedAccount.value;
  if (!account || account.status === "popout") {
    await hideEmbedded().catch(() => {});
    return;
  }
  await nextTick();
  const bounds = measureViewportBounds();
  if (!bounds) return;
  mountInFlight = true;
  try {
    await activateEmbedded(account.id, bounds);
  } catch (error) {
    showToast(String(error), { title: "启动 Dot 账号视图失败", kind: "error" });
  } finally {
    mountInFlight = false;
  }
}

function scheduleResizeSync() {
  if (resizeTimer !== null) window.clearTimeout(resizeTimer);
  resizeTimer = window.setTimeout(() => {
    resizeTimer = null;
    if (anyLocalModalOpen.value) return;
    const account = selectedAccount.value;
    if (account?.status !== "active") return;
    const bounds = measureViewportBounds();
    if (!bounds) return;
    void syncBounds(account.id, bounds).catch(() => {});
  }, 40);
}

function atExpiryBadge(account: DotAccountView): { label: string; tone: "ok" | "warn" | "danger" } | null {
  const exp = account.authExpiresAt;
  if (!exp) return null;
  const nowSec = Math.floor(Date.now() / 1000);
  const diff = exp - nowSec;
  if (diff <= 0) return { label: "AT 已过期", tone: "danger" };
  const hours = Math.floor(diff / 3600);
  if (hours < 24) return { label: `剩 ${Math.max(1, hours)}h`, tone: "warn" };
  const days = Math.floor(hours / 24);
  if (days <= 2) return { label: `剩 ${days} 天`, tone: "warn" };
  return { label: `剩 ${days} 天`, tone: "ok" };
}

async function handleRefreshAccountAt(account: DotAccountView) {
  if (refreshingAtId.value) return;
  refreshingAtId.value = account.id;
  try {
    await refreshDotAccountAt(account.id);
    await refreshAccounts();
    showToast(`已刷新「${account.name}」的 Access Token`, { kind: "success" });
  } catch (error) {
    showToast(String(error), { title: "刷新 AT 失败", kind: "error" });
  } finally {
    refreshingAtId.value = null;
  }
}

function notifyBackgroundDotReply(accountId: string, title: string, body: string) {
  showToast(`${title}：${body}`, { kind: "info", duration: 6000 });
  if (typeof Notification === "undefined") return;
  const sendNative = () => {
    try {
      const n = new Notification(title, { body });
      n.onclick = () => {
        window.focus();
        selectAccountById(accountId);
      };
    } catch {
      // ignore notification permission errors
    }
  };
  if (Notification.permission === "granted") {
    sendNative();
  } else if (Notification.permission === "default") {
    void Notification.requestPermission().then((p) => {
      if (p === "granted") sendNative();
    });
  }
}

async function pollBackgroundUnread() {
  try {
    const list = await peekDotAccountsLatest();
    for (const item of list) {
      const prev = lastSeenMsgByAccount.get(item.accountId);
      lastSeenMsgByAccount.set(item.accountId, item.latestMessageId);
      if (!unreadBaselineReady || !prev || prev === item.latestMessageId) continue;
      if (item.accountId === selectedId.value) continue;
      if (item.latestSender === "user") continue;
      unreadCounts.value = {
        ...unreadCounts.value,
        [item.accountId]: (unreadCounts.value[item.accountId] ?? 0) + 1,
      };
      notifyBackgroundDotReply(
        item.accountId,
        `${item.accountName} (${item.dotName}) 新回复`,
        item.latestPreview,
      );
    }
    unreadBaselineReady = true;
  } catch {
    // silent background poll
  }
}

async function selectAccount(account: DotAccountView) {
  selectedId.value = account.id;
  if (unreadCounts.value[account.id]) {
    const next = { ...unreadCounts.value };
    delete next[account.id];
    unreadCounts.value = next;
  }
  if (viewMode.value !== "web") {
    await hideEmbedded().catch(() => {});
    return;
  }
  if (account.status === "popout") {
    await hideEmbedded().catch(() => {});
    await popout(account.id);
    return;
  }
  await mountOrShowSelected();
}

function selectAccountById(accountId: string) {
  const found = accounts.value.find((a) => a.id === accountId);
  if (found) void selectAccount(found);
}

function handlePreviewOpenChange(open: boolean) {
  if (open && !railCollapsed.value) {
    railCollapsed.value = true;
  }
}

async function redockFromPopout(account: DotAccountView) {
  selectedId.value = account.id;
  await nextTick();
  const bounds = measureViewportBounds();
  if (!bounds) return;
  try {
    await activateEmbedded(account.id, bounds);
    showToast(`已将「${account.name}」收回主窗口`, { kind: "success" });
  } catch (error) {
    showToast(String(error), { title: "收回主窗口失败", kind: "error" });
  }
}

function openCreateModal() {
  editingId.value = null;
  formName.value = `Dot 账号 ${accounts.value.length + 1}`;
  formDotUrl.value = "https://chatgpt.com/dots";
  formProxyUrl.value = "";
  formNotes.value = "";
  formError.value = "";
  editorOpen.value = true;
}

function openEditModal(account: DotAccountView) {
  editingId.value = account.id;
  formName.value = account.name;
  formDotUrl.value = account.dotUrl;
  formProxyUrl.value = account.proxyUrl;
  formNotes.value = account.notes;
  formError.value = "";
  editorOpen.value = true;
}

async function submitAccountForm() {
  formError.value = "";
  try {
    const saved = await saveAccount(editingId.value, {
      name: formName.value,
      dotUrl: formDotUrl.value,
      proxyUrl: formProxyUrl.value,
      notes: formNotes.value,
    });
    selectedId.value = saved.id;
    editorOpen.value = false;
  } catch (error) {
    formError.value = String(error);
  }
}

function requestDelete(account: DotAccountView) {
  deleteTarget.value = account;
  deleteClearProfile.value = false;
}

async function confirmDelete() {
  const target = deleteTarget.value;
  if (!target) return;
  try {
    await removeAccount(target.id, deleteClearProfile.value);
    deleteTarget.value = null;
  } catch (error) {
    showToast(String(error), { title: "删除账号失败", kind: "error" });
  }
}

function openAuthModal(account: DotAccountView) {
  authTarget.value = account;
  authInput.value = "";
  authError.value = "";
}

async function submitImportAuth() {
  const target = authTarget.value;
  if (!target) return;
  authError.value = "";
  try {
    await importAuth(target.id, authInput.value);
    selectedId.value = target.id;
    authInput.value = "";
    authTarget.value = null;
  } catch (error) {
    authError.value = String(error);
  }
}

async function handleModalImportLocalCodex() {
  const target = authTarget.value;
  if (!target) return;
  authError.value = "";
  try {
    await importLocalCodexAuth(target.id);
    await refreshAccounts();
    showToast("已导入本机 ~/.codex/auth.json，免登录直连就绪", { kind: "success" });
    authTarget.value = null;
  } catch (error) {
    authError.value = String(error);
  }
}

async function handleClearAuth() {
  const target = authTarget.value;
  if (!target) return;
  authError.value = "";
  try {
    await clearAuth(target.id);
    authTarget.value = null;
  } catch (error) {
    authError.value = String(error);
  }
}

function authKindLabel(kind: DotAccountView["authKind"]): string {
  if (kind === "session+at") return "Session+AT";
  if (kind === "session") return "已导入 Session";
  if (kind === "access_token") return "已导入 AT";
  return "";
}

async function copyText(value: string, label: string) {
  if (!value) return;
  try {
    await navigator.clipboard.writeText(value);
    showToast(`已复制${label}`, { kind: "success" });
  } catch {
    showToast(`无法写入剪贴板，请手动复制${label}`, { kind: "warning" });
  }
}

async function copyPresetAndOpenSettings(preset: DotPromptPreset) {
  await copyText(preset.prompt, `「${preset.title}」指令`);
  promptModalOpen.value = false;
  if (selectedAccount.value) {
    await nextTick();
    await mountOrShowSelected();
    await navigate(selectedAccount.value.id, "personalization");
    showToast("已为你跳转至当前账号的个性化设置页，直接粘贴到 Dot 自定义指令即可", {
      kind: "info",
      duration: 6000,
    });
  }
}

watch(anyLocalModalOpen, (open) => {
  if (open) {
    void hideEmbedded().catch(() => {});
  } else {
    void mountOrShowSelected();
  }
});

watch(viewMode, () => {
  void mountOrShowSelected();
});

const handleResumeEvent = () => {
  if (!anyLocalModalOpen.value) {
    void mountOrShowSelected();
  }
};

async function handleOneClickTunnelHeal() {
  if (healingTunnel.value) return;
  healingTunnel.value = true;
  try {
    showToast("正在重启公网隧道并同步全部 Dot 插件…", { kind: "info", duration: 3500 });
    const res = await restartGlobalCloudflareTunnel();
    await refreshMcpContext();
    const liveUrl = (res.publicUrl || publicMcpUrl.value || "").trim();
    const normalizedUrl = liveUrl
      ? liveUrl.endsWith("/mcp")
        ? liveUrl
        : `${liveUrl.replace(/\/+$/, "")}/mcp`
      : "";
    if (!normalizedUrl) {
      showToast("隧道已启动但尚未返回地址，请前往「连接 AI 客户端」查看", { kind: "warning" });
      return;
    }
    const bearer = await getSharedSecret("bearer_token").catch(() => null);
    const readyAccounts = accounts.value.filter(
      (a) => a.authKind === "access_token" || a.authKind === "session+at",
    );
    let syncedCount = 0;
    for (const acc of readyAccounts) {
      try {
        const conns = await listDotConnectors(acc.id);
        const stale = conns.filter((c) => {
          const u = (c.baseUrl || "").trim();
          return (
            c.isCustomMcp &&
            u.length > 0 &&
            u !== normalizedUrl &&
            (u.includes("trycloudflare.com") || u.endsWith("/mcp"))
          );
        });
        for (const conn of stale) {
          await deleteDotConnectorLink(acc.id, conn.linkId, conn.connectorId);
          await installDotMcpConnector({
            accountId: acc.id,
            name: conn.name || "Coding Tools MCP",
            description: conn.description || "Local Coding Tools MCP Gateway",
            mcpUrl: normalizedUrl,
            authMode: bearer ? "bearer" : "none",
            bearerToken: bearer || "",
          });
          syncedCount += 1;
        }
      } catch {
        // keep syncing remaining accounts
      }
    }
    showToast(
      syncedCount > 0
        ? `公网隧道已恢复，已自动同步 ${syncedCount} 个 Dot 插件到新地址`
        : "公网隧道已恢复运行",
      { kind: "success", duration: 5000 },
    );
  } catch (error) {
    showToast(String(error), { title: "一键重连公网隧道失败", kind: "error", duration: 8000 });
  } finally {
    healingTunnel.value = false;
  }
}

async function openGlobalSearchModal() {
  globalSearchOpen.value = true;
  await nextTick();
  globalSearchInputRef.value?.focus();
  globalSearchInputRef.value?.select();
}

async function runGlobalSearch() {
  const q = globalSearchQuery.value.trim();
  if (!q) {
    globalSearchHits.value = [];
    return;
  }
  globalSearchBusy.value = true;
  try {
    globalSearchHits.value = await searchAllCachedMessages(q, 80);
  } finally {
    globalSearchBusy.value = false;
  }
}

function jumpToGlobalHit(hit: GlobalCachedSearchHit) {
  globalSearchOpen.value = false;
  viewMode.value = "sync";
  if (selectedId.value !== hit.accountId) {
    selectAccountById(hit.accountId);
  }
  pendingJumpMessageId.value = null;
  void nextTick(() => {
    pendingJumpMessageId.value = hit.messageId;
  });
}

function handleWorkbenchKeydown(event: KeyboardEvent) {
  if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === "f") {
    event.preventDefault();
    void openGlobalSearchModal();
  }
}

async function refreshCuaStatus() {
  try {
    cuaStatus.value = await getCuaDriverStatus();
  } catch {
    // ignore
  }
}

onMounted(() => {
  window.addEventListener("resize", scheduleResizeSync);
  window.addEventListener("dot-webview-resume", handleResumeEvent);
  window.addEventListener("keydown", handleWorkbenchKeydown);
  void listen("dot-accounts-changed", () => {
    void refreshAccounts();
  }).then((fn) => {
    unlistenAccountsChanged = fn;
  });
  if (viewportRef.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => scheduleResizeSync());
    resizeObserver.observe(viewportRef.value);
  }
  void (async () => {
    await Promise.all([refreshAccounts(), refreshMcpContext(), refreshCuaStatus()]);
    if (selectedAccount.value && selectedAccount.value.status !== "popout") {
      await mountOrShowSelected();
    }
  })();
  mcpRefreshTimer = window.setInterval(() => {
    void refreshMcpContext();
  }, 12000);
  void pollBackgroundUnread();
  unreadPollTimer = window.setInterval(() => {
    void pollBackgroundUnread();
  }, 18000);
});

onBeforeRouteLeave(() => {
  void hideEmbedded().catch(() => {});
});

onBeforeUnmount(() => {
  if (resizeTimer !== null) window.clearTimeout(resizeTimer);
  if (mcpRefreshTimer !== null) window.clearInterval(mcpRefreshTimer);
  if (unreadPollTimer !== null) window.clearInterval(unreadPollTimer);
  resizeObserver?.disconnect();
  unlistenAccountsChanged?.();
  window.removeEventListener("resize", scheduleResizeSync);
  window.removeEventListener("dot-webview-resume", handleResumeEvent);
  window.removeEventListener("keydown", handleWorkbenchKeydown);
  void hideEmbedded().catch(() => {});
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col bg-[var(--ui-bg)]">
    <!-- Top Workspace Control Strip -->
    <header class="flex shrink-0 items-center justify-between gap-3 border-b border-[var(--ui-line)] bg-[var(--ui-surface)] px-4 py-2">
      <div class="flex min-w-0 items-center gap-2.5">
        <div class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]">
          <Bot :size="15" />
        </div>
        <h1 class="shrink-0 text-[13.5px] font-semibold text-[var(--ui-text)]">Dot 多账号</h1>
        <div class="inline-flex shrink-0 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-0.5 text-[11px]">
          <button
            type="button"
            class="rounded-full px-2.5 py-0.5 font-medium transition"
            :class="viewMode === 'sync' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
            @click="viewMode = 'sync'"
          >
            官方 Dot 同步
          </button>
          <button
            type="button"
            class="rounded-full px-2.5 py-0.5 font-medium transition"
            :class="viewMode === 'web' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
            @click="viewMode = 'web'"
          >
            官方网页
          </button>
        </div>
      </div>

      <!-- Global MCP Quick Copy + Add Account -->
      <div class="flex min-w-0 items-center gap-1.5">
        <template v-if="tunnelRunning && publicMcpUrl">
          <button
            type="button"
            class="inline-flex h-7.5 max-w-[260px] items-center gap-1.5 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 text-xs text-[var(--ui-text-secondary)] transition hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
            :title="`公网 MCP 已运行 · 点击复制：${publicMcpUrl}`"
            @click="copyText(publicMcpUrl, '公网 MCP 地址')"
          >
            <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--ui-success)]" />
            <span class="truncate font-mono text-[11px]">{{ publicMcpUrl }}</span>
            <Copy :size="11.5" class="shrink-0 opacity-70" />
          </button>
          <button
            v-if="isQuickTunnel"
            type="button"
            class="shrink-0 whitespace-nowrap rounded-full border border-[color-mix(in_srgb,var(--ui-warning)_35%,transparent)] bg-[var(--ui-warning-soft)] px-2 py-0.5 text-[10.5px] text-[var(--ui-warning)] transition hover:opacity-90"
            title="Cloudflare 临时域名，点击前往「连接 AI 客户端」切换固定 FRP 或重启隧道"
            @click="router.push('/settings/connection')"
          >
            临时域名
          </button>
        </template>
        <button
          v-else
          type="button"
          class="inline-flex h-7.5 items-center gap-1.5 whitespace-nowrap rounded-full border border-[var(--ui-warning)]/45 bg-[var(--ui-warning-soft)] px-2.5 text-xs text-[var(--ui-warning)] transition hover:opacity-90"
          :disabled="healingTunnel"
          :title="tunnelDetail || '点击原地重启公网隧道并自动同步全部 Dot 账号的 MCP 插件'"
          @click="handleOneClickTunnelHeal"
        >
          <LoaderCircle v-if="healingTunnel" :size="12.5" class="shrink-0 animate-spin" />
          <AlertTriangle v-else :size="12.5" class="shrink-0" />
          <span>{{ healingTunnel ? "正在重连并同步…" : "公网隧道已停止 · 一键重连" }}</span>
        </button>
        <button
          v-if="!tunnelRunning"
          type="button"
          class="ui-icon-button h-7.5 w-7.5 shrink-0"
          title="前往「连接 AI 客户端」配置代理或切换固定隧道"
          @click="router.push('/settings/connection')"
        >
          <SlidersHorizontal :size="12.5" />
        </button>

        <button
          type="button"
          class="inline-flex h-7.5 items-center gap-1.5 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 text-xs text-[var(--ui-text-secondary)] transition hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
          title="跨全部 Dot 账号离线历史全局搜索 (Ctrl+Shift+F)"
          @click="openGlobalSearchModal"
        >
          <Search :size="12.5" />
          <span>全局搜索</span>
        </button>

        <button
          v-if="oauthPasscode && viewMode === 'web'"
          type="button"
          class="inline-flex h-7.5 items-center gap-1 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 text-xs text-[var(--ui-text-secondary)] transition hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
          title="复制 OAuth 授权口令"
          @click="copyText(oauthPasscode, 'OAuth 授权口令')"
        >
          <KeyRound :size="12.5" class="text-[var(--ui-accent)]" />
          <span>口令</span>
        </button>

        <BaseButton v-if="viewMode === 'web'" variant="secondary" size="sm" @click="promptModalOpen = true">
          <Sparkles :size="13" />
          <span>6.3 Astra 路由指令</span>
        </BaseButton>
        <button
          type="button"
          class="inline-flex h-7.5 items-center gap-1.5 rounded-full border px-2.5 text-xs transition"
          :class="
            cuaStatus?.upstreamEnabled
              ? 'border-[var(--ui-success)]/45 bg-[var(--ui-success-soft)] text-[var(--ui-success)]'
              : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]'
          "
          title="管理本机 Cua Driver 电脑操控开关与权限白名单"
          @click="cuaModalOpen = true"
        >
          <Monitor :size="13" />
          <span>{{ cuaStatus?.upstreamEnabled ? "电脑控制 · 已开" : "电脑控制" }}</span>
        </button>
        <BaseButton variant="primary" size="sm" @click="openCreateModal">
          <Plus :size="13.5" />
          <span>添加账号</span>
        </BaseButton>
      </div>
    </header>

    <!-- Main Split: Left Account List + Right Native Dot Viewport -->
    <div class="flex min-h-0 flex-1">
      <!-- Left Account Rail -->
      <aside
        class="flex shrink-0 flex-col border-r border-[var(--ui-line)] bg-[var(--ui-surface)] transition-all duration-150"
        :class="railCollapsed ? 'w-12' : 'w-60'"
      >
        <div
          class="flex items-center border-b border-[var(--ui-line)] py-2"
          :class="railCollapsed ? 'justify-center px-1' : 'justify-between px-3'"
        >
          <span v-if="!railCollapsed" class="text-xs font-medium text-[var(--ui-text-secondary)]">
            账号列表 ({{ accounts.length }})
          </span>
          <div class="flex items-center gap-0.5">
            <button
              v-if="!railCollapsed"
              type="button"
              class="ui-icon-button h-7 w-7"
              title="刷新状态"
              aria-label="刷新状态"
              @click="refreshAccounts(); refreshMcpContext()"
            >
              <RefreshCw :size="13.5" />
            </button>
            <button
              type="button"
              class="inline-flex h-6 items-center justify-center rounded-md text-[var(--ui-text-muted)] transition hover:bg-[var(--ui-surface-hover)] hover:text-[var(--ui-text)]"
              :class="railCollapsed ? 'w-8 gap-0.5 text-[10.5px]' : 'w-6'"
              :title="railCollapsed ? '展开账号列表' : '收起账号列表'"
              :aria-label="railCollapsed ? '展开账号列表' : '收起账号列表'"
              @click="railCollapsed = !railCollapsed"
            >
              <ChevronRight v-if="railCollapsed" :size="14" />
              <ChevronLeft v-else :size="14" />
            </button>
          </div>
        </div>

        <!-- Collapsed Quick-Switch Strip -->
        <div v-if="railCollapsed" class="flex min-h-0 flex-1 flex-col items-center gap-2 overflow-y-auto py-2">
          <button
            v-for="(account, idx) in accounts"
            :key="account.id"
            type="button"
            class="relative flex h-8 w-8 items-center justify-center rounded-xl border text-xs font-semibold transition"
            :class="
              account.id === selectedId
                ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]'
                : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)]'
            "
            :title="`${account.name}（${statusMeta(account).label}）`"
            @click="selectAccount(account)"
          >
            <span>{{ idx + 1 }}</span>
            <span
              v-if="unreadCounts[account.id]"
              class="absolute -right-1 -top-1 flex h-4 min-w-4 items-center justify-center rounded-full bg-[var(--ui-danger)] px-1 text-[9.5px] font-bold text-white"
            >
              {{ unreadCounts[account.id] }}
            </span>
            <span
              class="absolute -bottom-0.5 -right-0.5 h-2 w-2 rounded-full border border-[var(--ui-surface)]"
              :class="
                statusMeta(account).pill === 'running' || statusMeta(account).pill === 'success'
                  ? 'bg-[var(--ui-success)]'
                  : statusMeta(account).pill === 'warning' || statusMeta(account).pill === 'info'
                    ? 'bg-[var(--ui-warning)]'
                    : 'bg-[var(--ui-text-muted)]/50'
              "
            />
          </button>
          <button
            type="button"
            class="ui-icon-button h-8 w-8"
            title="添加账号"
            aria-label="添加账号"
            @click="openCreateModal"
          >
            <Plus :size="14" />
          </button>
        </div>

        <div v-else class="min-h-0 flex-1 space-y-1.5 overflow-y-auto p-2">
          <div
            v-if="!accounts.length"
            class="rounded-xl border border-dashed border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-4 text-center"
          >
            <p class="text-xs font-medium text-[var(--ui-text)]">还没有 Dot 账号</p>
            <p class="mt-1 text-[11px] leading-relaxed text-[var(--ui-text-muted)]">
              添加多个账号即可同时登录不同 ChatGPT / Dot，互不干扰。
            </p>
            <BaseButton class="mt-3" variant="primary" size="sm" @click="openCreateModal">
              <Plus :size="13" />
              <span>新建账号</span>
            </BaseButton>
          </div>

          <div
            v-for="account in accounts"
            :key="account.id"
            role="button"
            tabindex="0"
            class="group cursor-pointer rounded-xl border p-2.5 transition"
            :class="
              account.id === selectedId
                ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)]'
                : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] hover:border-[var(--ui-line-strong)] hover:bg-[var(--ui-surface-hover)]'
            "
            @click="selectAccount(account)"
            @keydown.enter="selectAccount(account)"
          >
            <div class="flex items-start justify-between gap-1.5">
              <div class="min-w-0 flex-1">
                <p class="truncate text-xs font-semibold text-[var(--ui-text)]">
                  <span>{{ account.name }}</span>
                  <span
                    v-if="unreadCounts[account.id]"
                    class="ml-1.5 inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-[var(--ui-danger)] px-1 text-[9.5px] font-bold text-white align-middle"
                  >
                    {{ unreadCounts[account.id] }}
                  </span>
                </p>
                <p v-if="account.notes" class="mt-0.5 truncate text-[11px] text-[var(--ui-text-muted)]">
                  {{ account.notes }}
                </p>
              </div>
              <StatusPill :status="statusMeta(account).pill" :label="statusMeta(account).label" />
            </div>

            <div v-if="account.proxyUrl" class="mt-1.5 truncate font-mono text-[10.5px] text-[var(--ui-text-muted)]">
              代理: {{ account.proxyUrl }}
            </div>
            <div v-if="account.authKind" class="mt-1 flex flex-wrap items-center gap-1">
              <span class="inline-flex items-center gap-1 rounded-full bg-[var(--ui-success-soft)] px-2 py-0.5 text-[10.5px] text-[var(--ui-success)]">
                <KeyRound :size="10.5" />
                <span>{{ authKindLabel(account.authKind) }}</span>
              </span>
              <span
                v-if="atExpiryBadge(account)"
                class="rounded-full px-1.5 py-0.5 text-[10px] font-medium"
                :class="
                  atExpiryBadge(account)?.tone === 'danger'
                    ? 'bg-[var(--ui-danger-soft)] text-[var(--ui-danger)]'
                    : atExpiryBadge(account)?.tone === 'warn'
                      ? 'bg-[var(--ui-warning-soft)] text-[var(--ui-warning)]'
                      : 'bg-[var(--ui-surface)] text-[var(--ui-text-muted)]'
                "
              >
                {{ atExpiryBadge(account)?.label }}
              </span>
            </div>

            <div class="mt-2 flex items-center justify-end gap-1 border-t border-[var(--ui-line)]/60 pt-1.5">
              <button
                v-if="account.authKind"
                type="button"
                class="ui-icon-button h-6 w-6"
                title="一键刷新 AT（使用已保存的 Session Cookie 或本机 Codex 登录续期）"
                aria-label="刷新 AT"
                :disabled="refreshingAtId === account.id"
                @click.stop="handleRefreshAccountAt(account)"
              >
                <RefreshCw :size="11.5" :class="{ 'animate-spin': refreshingAtId === account.id }" />
              </button>
              <button
                type="button"
                class="ui-icon-button h-6 w-6"
                title="导入 Session Cookie 或 Access Token (AT) 免登录"
                aria-label="导入 AT 或 Session"
                @click.stop="openAuthModal(account)"
              >
                <KeyRound :size="12" />
              </button>
              <button
                type="button"
                class="ui-icon-button h-6 w-6"
                title="编辑账号"
                aria-label="编辑账号"
                @click.stop="openEditModal(account)"
              >
                <Pencil :size="12" />
              </button>
              <button
                type="button"
                class="ui-icon-button h-6 w-6"
                title="在独立窗口弹出（方便双号并排）"
                aria-label="独立窗口弹出"
                @click.stop="popout(account.id)"
              >
                <ExternalLink :size="12" />
              </button>
              <button
                v-if="account.status !== 'hibernated'"
                type="button"
                class="ui-icon-button h-6 w-6"
                title="休眠释放内存（保留登录态）"
                aria-label="休眠释放内存"
                @click.stop="hibernate(account.id)"
              >
                <MoonStar :size="12" />
              </button>
              <button
                type="button"
                class="ui-icon-button h-6 w-6 text-[var(--ui-danger)]"
                title="删除账号"
                aria-label="删除账号"
                @click.stop="requestDelete(account)"
              >
                <Trash2 :size="12" />
              </button>
            </div>
          </div>
        </div>

        <div v-if="!railCollapsed" class="border-t border-[var(--ui-line)] px-3 py-2 text-[11px] leading-relaxed text-[var(--ui-text-muted)]">
          支持原生 <strong class="text-[var(--ui-text-secondary)]">@插件</strong>、拖拽添加文件与
          <strong class="text-[var(--ui-text-secondary)]">Ctrl+V</strong> 粘贴图片。
        </div>
      </aside>

      <!-- Right Side: Account Toolbar + Native WebView Host -->
      <section class="flex min-w-0 flex-1 flex-col">
        <DotRoomSyncPanel
          v-if="viewMode === 'sync' && selectedAccount"
          :account="selectedAccount"
          :all-accounts="accounts"
          :public-mcp-url="publicMcpUrl"
          :tunnel-running="tunnelRunning"
          :jump-message-id="pendingJumpMessageId"
          :presets="presets"
          @open-auth="openAuthModal"
          @auth-updated="refreshAccounts"
          @select-account="selectAccountById"
          @refresh-mcp="refreshMcpContext"
          @preview-open-change="handlePreviewOpenChange"
          @open-connection="router.push('/settings/connection')"
          @jump-handled="pendingJumpMessageId = null"
        />

        <template v-else>
        <div
          v-if="selectedAccount && viewMode === 'web'"
          class="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-1.5"
        >
          <div class="flex min-w-0 items-center gap-2">
            <span class="truncate text-xs font-semibold text-[var(--ui-text)]">
              {{ selectedAccount.name }}
            </span>
            <span class="truncate font-mono text-[11px] text-[var(--ui-text-muted)]">
              {{ selectedAccount.dotUrl }}
            </span>
          </div>

          <div class="flex items-center gap-1">
            <BaseButton
              variant="secondary"
              size="sm"
              title="粘贴 Session Cookie 或 Access Token (AT) 免密码登录"
              @click="openAuthModal(selectedAccount)"
            >
              <KeyRound :size="13" />
              <span>导入 AT / Session</span>
            </BaseButton>
            <BaseButton variant="ghost" size="sm" @click="navigate(selectedAccount.id, 'dot')">
              <Home :size="13" />
              <span>Dot</span>
            </BaseButton>
            <BaseButton
              variant="ghost"
              size="sm"
              title="打开当前账号的 ChatGPT 个性化设置，填入 Dot 自定义指令"
              @click="navigate(selectedAccount.id, 'personalization')"
            >
              <SlidersHorizontal :size="13" />
              <span>个性设置</span>
            </BaseButton>
            <BaseButton variant="ghost" size="sm" @click="reload(selectedAccount.id)">
              <RefreshCw :size="13" />
              <span>刷新</span>
            </BaseButton>
            <BaseButton
              v-if="selectedAccount.status === 'popout'"
              variant="secondary"
              size="sm"
              @click="redockFromPopout(selectedAccount)"
            >
              <span>收回主窗口</span>
            </BaseButton>
            <BaseButton
              v-else
              variant="ghost"
              size="sm"
              @click="popout(selectedAccount.id)"
            >
              <ExternalLink :size="13" />
              <span>独立窗口</span>
            </BaseButton>
            <BaseButton
              v-if="selectedAccount.status !== 'hibernated'"
              variant="ghost"
              size="sm"
              @click="hibernate(selectedAccount.id)"
            >
              <MoonStar :size="13" />
              <span>休眠</span>
            </BaseButton>
          </div>
        </div>

        <!-- Native WebView2 Bounds Anchor -->
        <div ref="viewportRef" class="relative flex min-h-0 flex-1 items-center justify-center bg-[var(--ui-bg)]">
          <div
            v-if="!selectedAccount"
            class="max-w-md px-6 text-center"
          >
            <div class="mx-auto flex h-12 w-12 items-center justify-center rounded-2xl bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]">
              <Bot :size="24" />
            </div>
            <h2 class="mt-4 text-base font-semibold text-[var(--ui-text)]">在一个桌面端里同时管理多个 Dot 账号</h2>
            <p class="mt-2 text-xs leading-relaxed text-[var(--ui-text-muted)]">
              每个账号拥有独立的本地浏览器数据目录，登录态完全隔离、重启保留；页面原生运行官方 ChatGPT Dot，完整支持 @Coding Tools MCP 插件、拖拽传文件与 Ctrl+V 贴图。
            </p>
            <div class="mt-4 flex justify-center gap-2">
              <BaseButton variant="primary" @click="openCreateModal">
                <Plus :size="14" />
                <span>添加第一个 Dot 账号</span>
              </BaseButton>
              <BaseButton variant="secondary" @click="promptModalOpen = true">
                <Sparkles :size="14" />
                <span>查看 6.3 Astra 路由指令</span>
              </BaseButton>
            </div>
          </div>

          <div
            v-else-if="selectedAccount.status === 'popout'"
            class="max-w-md rounded-2xl border border-[var(--ui-line)] bg-[var(--ui-surface)] p-6 text-center"
          >
            <p class="text-sm font-semibold text-[var(--ui-text)]">
              「{{ selectedAccount.name }}」已在独立窗口运行
            </p>
            <p class="mt-1.5 text-xs text-[var(--ui-text-muted)]">
              你可以同时打开多个独立窗口并排查看不同 Dot 账号，或随时收回主窗口标签区。
            </p>
            <div class="mt-4 flex justify-center gap-2">
              <BaseButton variant="primary" size="sm" @click="popout(selectedAccount.id)">
                <ExternalLink :size="13" />
                <span>置前独立窗口</span>
              </BaseButton>
              <BaseButton variant="secondary" size="sm" @click="redockFromPopout(selectedAccount)">
                <span>收回主窗口</span>
              </BaseButton>
            </div>
          </div>

          <div
            v-else-if="selectedAccount.status === 'hibernated'"
            class="max-w-md rounded-2xl border border-[var(--ui-line)] bg-[var(--ui-surface)] p-6 text-center"
          >
            <p class="text-sm font-semibold text-[var(--ui-text)]">
              「{{ selectedAccount.name }}」当前处于休眠状态
            </p>
            <p class="mt-1.5 text-xs text-[var(--ui-text-muted)]">
              本地 Cookie 与登录态已保存在独立隔离目录，点击下方按钮即可立即唤醒。
            </p>
            <div class="mt-4 flex justify-center gap-2">
              <BaseButton variant="primary" size="sm" @click="mountOrShowSelected()">
                <span>唤醒 Dot 视图</span>
              </BaseButton>
              <BaseButton variant="secondary" size="sm" @click="popout(selectedAccount.id)">
                <ExternalLink :size="13" />
                <span>在独立窗口打开</span>
              </BaseButton>
            </div>
          </div>

          <div
            v-else-if="anyLocalModalOpen"
            class="text-xs text-[var(--ui-text-muted)]"
          >
            Dot 视图已暂时收起，关闭弹窗后自动恢复…
          </div>
        </div>
        </template>
      </section>
    </div>

    <!-- Add / Edit Account Modal -->
    <ModalDialog
      :open="editorOpen"
      :title="editingId ? '编辑 Dot 账号' : '添加 Dot 账号'"
      description="每个账号使用独立的本地浏览器目录隔离 Cookie 与登录状态，可单独配置代理与专属 Dot 链接。"
      @close="editorOpen = false"
    >
      <form class="space-y-3.5" @submit.prevent="submitAccountForm">
        <div>
          <label class="mb-1 block text-xs font-medium text-[var(--ui-text)]" for="dot-acc-name">
            账号名称 *
          </label>
          <input
            id="dot-acc-name"
            v-model="formName"
            type="text"
            maxlength="60"
            required
            placeholder="例如：Plus 主号 / Team 备用号"
            class="h-9 w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
        </div>

        <div>
          <label class="mb-1 block text-xs font-medium text-[var(--ui-text)]" for="dot-acc-url">
            Dot 入口地址（选填）
          </label>
          <input
            id="dot-acc-url"
            v-model="formDotUrl"
            type="url"
            placeholder="https://chatgpt.com/dots 或具体 https://chatgpt.com/dots/<id>"
            class="h-9 w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
          <p class="mt-1 text-[11px] text-[var(--ui-text-muted)]">
            留空默认打开 https://chatgpt.com/dots；登录该账号后可把具体 Dot 链接填回此处，下次直达。
          </p>
        </div>

        <div>
          <label class="mb-1 block text-xs font-medium text-[var(--ui-text)]" for="dot-acc-proxy">
            独立代理地址（选填）
          </label>
          <input
            id="dot-acc-proxy"
            v-model="formProxyUrl"
            type="text"
            placeholder="例如：http://127.0.0.1:7890 或 socks5://127.0.0.1:1080"
            class="h-9 w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
          <p class="mt-1 text-[11px] text-[var(--ui-text-muted)]">
            留空继承系统代理；修改代理后会自动重启该账号的 WebView 容器生效。
          </p>
        </div>

        <div>
          <label class="mb-1 block text-xs font-medium text-[var(--ui-text)]" for="dot-acc-notes">
            备注（选填）
          </label>
          <input
            id="dot-acc-notes"
            v-model="formNotes"
            type="text"
            maxlength="200"
            placeholder="例如：绑了前端仓库 / 已注入 6.3 Astra 指令"
            class="h-9 w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
        </div>

        <p v-if="formError" class="rounded-lg bg-[var(--ui-danger-soft)] px-3 py-2 text-xs text-[var(--ui-danger)]">
          {{ formError }}
        </p>

        <div class="flex justify-end gap-2 pt-2">
          <BaseButton variant="secondary" type="button" @click="editorOpen = false">取消</BaseButton>
          <BaseButton variant="primary" type="submit" :busy="busy">
            {{ editingId ? "保存修改" : "创建并打开" }}
          </BaseButton>
        </div>
      </form>
    </ModalDialog>

    <!-- 6.3 Astra Prompt Presets Modal -->
    <ModalDialog
      :open="promptModalOpen"
      title="Dot 全局路由 GPT-6.3 Astra 指令模板"
      description="在每个 Dot 账号的「ChatGPT 个性化设置 → Dot 自定义指令」中粘贴以下模板，即可在不走反代的前提下委派 GPT-6.3 Astra + persistent，并防止创建 Codex 任务扣共享额度。"
      @close="promptModalOpen = false"
    >
      <div class="max-h-[62vh] space-y-3 overflow-y-auto pr-1">
        <div
          v-for="preset in presets"
          :key="preset.id"
          class="rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3.5"
        >
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <strong class="text-xs font-semibold text-[var(--ui-text)]">{{ preset.title }}</strong>
              <span class="rounded-full bg-[var(--ui-accent-soft)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--ui-accent)]">
                {{ preset.badge }}
              </span>
            </div>
            <div class="flex items-center gap-1.5">
              <BaseButton variant="secondary" size="sm" @click="copyText(preset.prompt, preset.title)">
                <Copy :size="12.5" />
                <span>复制指令</span>
              </BaseButton>
              <BaseButton
                v-if="selectedAccount"
                variant="primary"
                size="sm"
                @click="copyPresetAndOpenSettings(preset)"
              >
                <SlidersHorizontal :size="12.5" />
                <span>复制并去设置页</span>
              </BaseButton>
            </div>
          </div>
          <p class="mt-1.5 text-[11.5px] text-[var(--ui-text-muted)]">{{ preset.summary }}</p>
          <pre class="mt-2.5 max-h-44 overflow-y-auto whitespace-pre-wrap rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] p-2.5 font-mono text-[11px] leading-relaxed text-[var(--ui-text-secondary)]">{{ preset.prompt }}</pre>
        </div>
      </div>
    </ModalDialog>

    <!-- Delete Account Modal -->
    <ModalDialog
      :open="deleteTarget !== null"
      title="删除 Dot 账号"
      :description="deleteTarget ? `确认移除账号「${deleteTarget.name}」？` : ''"
      @close="deleteTarget = null"
    >
      <div class="space-y-4">
        <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3 text-xs text-[var(--ui-text)]">
          <input v-model="deleteClearProfile" type="checkbox" class="mt-0.5" />
          <span>
            <strong>同时清空该账号的本地 Cookie 与缓存目录</strong>
            <span class="mt-0.5 block text-[11px] text-[var(--ui-text-muted)]">
              勾选后会彻底删除登录态磁盘数据，不可恢复。
            </span>
          </span>
        </label>
        <div class="flex justify-end gap-2">
          <BaseButton variant="secondary" @click="deleteTarget = null">取消</BaseButton>
          <BaseButton variant="danger" :busy="busy" @click="confirmDelete">确认删除</BaseButton>
        </div>
      </div>
    </ModalDialog>

    <!-- Import Session Cookie / Access Token Modal -->
    <ModalDialog
      :open="authTarget !== null"
      :title="authTarget ? `免登录导入凭据 · ${authTarget.name}` : '导入凭据'"
      description="支持直接粘贴 Session Cookie（__Secure-next-auth.session-token / 完整 Cookie / Cookie-Editor JSON）或 Access Token (AT / /api/auth/session JSON / Codex auth.json)，自动识别格式并隔离注入到当前账号的 WebView2。"
      @close="authTarget = null"
    >
      <form class="space-y-3.5" @submit.prevent="submitImportAuth">
        <div class="rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3 text-[11.5px] leading-relaxed text-[var(--ui-text-secondary)]">
          <p><strong class="text-[var(--ui-text)]">1. Session Cookie（最稳推荐）</strong>：粘贴 <code class="font-mono">__Secure-next-auth.session-token</code> 值、浏览器 DevTools 的 <code class="font-mono">Cookie:</code> 字符串或 Cookie-Editor 导出的 JSON 数组，直接写入该账号独立 Cookie 库，完整原生登录态。</p>
          <p class="mt-1.5"><strong class="text-[var(--ui-text)]">2. Access Token (AT)</strong>：粘贴 <code class="font-mono">eyJ...</code> JWT、<code class="font-mono">/api/auth/session</code> 返回 JSON 或 Codex <code class="font-mono">auth.json</code>，自动接管 <code class="font-mono">/api/auth/session</code> 与 <code class="font-mono">/backend-api/*</code> 认证头。</p>
        </div>

        <div>
          <label class="mb-1 block text-xs font-medium text-[var(--ui-text)]" for="dot-auth-raw">
            粘贴 Session Token / Cookie / AT / JSON
          </label>
          <textarea
            id="dot-auth-raw"
            v-model="authInput"
            rows="5"
            required
            spellcheck="false"
            placeholder="粘贴 __Secure-next-auth.session-token、Cookie 字符串、Cookie JSON 或 eyJ... Access Token"
            class="w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
        </div>

        <p v-if="authError" class="rounded-lg bg-[var(--ui-danger-soft)] px-3 py-2 text-xs text-[var(--ui-danger)]">
          {{ authError }}
        </p>

        <div class="flex items-center justify-between gap-2 pt-1">
          <div class="flex items-center gap-1.5">
            <BaseButton
              variant="secondary"
              type="button"
              size="sm"
              :busy="busy"
              @click="handleModalImportLocalCodex"
            >
              导入本机 Codex 登录
            </BaseButton>
            <BaseButton
              v-if="authTarget?.authKind"
              variant="danger"
              type="button"
              size="sm"
              :busy="busy"
              @click="handleClearAuth"
            >
              清除凭据
            </BaseButton>
          </div>
          <div class="flex gap-2">
            <BaseButton variant="secondary" type="button" @click="authTarget = null">取消</BaseButton>
            <BaseButton variant="primary" type="submit" :busy="busy">注入并加载</BaseButton>
          </div>
        </div>
      </form>
    </ModalDialog>

    <!-- Cua Driver Quick Toggle & Permission Gate Modal -->
    <ModalDialog
      :open="cuaModalOpen"
      title="本机电脑操作 · Cua Driver 权限面板"
      description="配置 Windows 电脑操控开关与安全权限档位，开启后 Dot 通过现有 Coding Tools MCP 隧道直接调用。"
      @close="cuaModalOpen = false"
    >
      <div class="max-h-[72vh] overflow-y-auto pr-1">
        <CuaDriverPanel compact @status-change="cuaStatus = $event" />
      </div>
    </ModalDialog>

    <!-- Feature 6: Cross-Account Global Cached History Search Modal (Ctrl+Shift+F) -->
    <ModalDialog
      :open="globalSearchOpen"
      title="跨账号全局历史搜索 (Ctrl+Shift+F)"
      description="检索已本地缓存的全部 Dot 账号聊天记录与附件名，点击任意结果直跳对应账号与消息。"
      @close="globalSearchOpen = false"
    >
      <div class="space-y-3 text-xs">
        <div class="flex items-center gap-2 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-1.5 focus-within:border-[var(--ui-accent)]">
          <Search :size="14" class="shrink-0 text-[var(--ui-accent)]" />
          <input
            ref="globalSearchInputRef"
            v-model="globalSearchQuery"
            type="text"
            placeholder="输入关键词搜索所有 Dot 历史消息或附件名…"
            class="min-w-0 flex-1 bg-transparent text-xs text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
            @input="runGlobalSearch"
            @keydown.enter.prevent="runGlobalSearch"
          />
          <LoaderCircle v-if="globalSearchBusy" :size="13" class="animate-spin text-[var(--ui-accent)]" />
        </div>

        <div class="max-h-80 space-y-1.5 overflow-y-auto pr-1">
          <div v-if="!globalSearchQuery.trim()" class="py-8 text-center text-[var(--ui-text-muted)]">
            输入关键词即可即时检索本地已缓存的全部 Dot 账号消息。
          </div>
          <div v-else-if="!globalSearchHits.length && !globalSearchBusy" class="py-8 text-center text-[var(--ui-text-muted)]">
            在已缓存的历史消息中没有找到匹配结果。
          </div>
          <button
            v-for="hit in globalSearchHits"
            :key="`${hit.accountId}-${hit.messageId}`"
            type="button"
            class="block w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-2.5 text-left transition hover:border-[var(--ui-accent)] hover:bg-[var(--ui-surface-hover)]"
            @click="jumpToGlobalHit(hit)"
          >
            <div class="flex items-center justify-between gap-2 text-[10.5px] text-[var(--ui-text-muted)]">
              <span class="font-medium text-[var(--ui-accent)]">
                {{ hit.accountName }} · {{ hit.dotName }} · {{ hit.sender === "user" ? "我" : "Dot" }}
              </span>
              <span class="font-mono">{{ (hit.createdAt || "").slice(0, 16).replace("T", " ") }}</span>
            </div>
            <p class="mt-1 line-clamp-2 text-[11.5px] leading-relaxed text-[var(--ui-text)]">
              {{ hit.snippet }}
            </p>
          </button>
        </div>
      </div>
    </ModalDialog>
  </div>
</template>
