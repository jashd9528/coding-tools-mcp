import { computed, ref } from "vue";
import {
  activateDotWebview,
  clearDotAccountAuth,
  createDotAccount,
  deleteDotAccount,
  hibernateDotWebview,
  hideAllDotWebviews,
  importDotAccountAuth,
  listDotAccounts,
  listDotPromptPresets,
  navigateDotWebview,
  popoutDotWebview,
  reloadDotWebview,
  resizeDotWebview,
  updateDotAccount,
  type DotAccountInput,
  type DotAccountView,
  type DotPromptPreset,
  type DotWebviewBounds,
} from "$lib/api/dot-accounts";
import {
  getGlobalGatewayConfig,
  getGlobalGatewayStatus,
  type GlobalGatewayConfigDto,
  type GlobalGatewayStatusDto,
} from "$lib/api/global-gateway";
import { getSharedSecret } from "$lib/api/secrets";
import { showToast } from "$lib/stores/toast";

export function useDotAccounts() {
  const accounts = ref<DotAccountView[]>([]);
  const presets = ref<DotPromptPreset[]>([]);
  const selectedId = ref<string | null>(null);
  const loading = ref(false);
  const busy = ref(false);
  const gatewayStatus = ref<GlobalGatewayStatusDto | null>(null);
  const gatewayConfig = ref<GlobalGatewayConfigDto | null>(null);
  const oauthPasscode = ref<string>("");

  const selectedAccount = computed(
    () => accounts.value.find((item) => item.id === selectedId.value) ?? null,
  );

  const tunnelRunning = computed(() => gatewayStatus.value?.state === "running");
  const tunnelDetail = computed(() => gatewayStatus.value?.detail || "");

  const publicMcpUrl = computed(() => {
    const raw = (gatewayStatus.value?.publicUrl || gatewayConfig.value?.publicUrl || "").trim();
    if (!raw) return "";
    return raw.endsWith("/mcp") ? raw : `${raw.replace(/\/+$/, "")}/mcp`;
  });

  const isQuickTunnel = computed(
    () =>
      gatewayConfig.value?.tunnelType === "cloudflare" &&
      gatewayConfig.value?.cloudflareMode === "quick",
  );

  function upsertAccount(updated: DotAccountView) {
    const idx = accounts.value.findIndex((item) => item.id === updated.id);
    if (idx >= 0) {
      accounts.value[idx] = updated;
    } else {
      accounts.value.push(updated);
    }
  }

  async function refreshAccounts() {
    loading.value = true;
    try {
      const [list, presetList] = await Promise.all([listDotAccounts(), listDotPromptPresets()]);
      accounts.value = list;
      presets.value = presetList;
      if (selectedId.value && !list.some((item) => item.id === selectedId.value)) {
        selectedId.value = list[0]?.id ?? null;
      } else if (!selectedId.value && list.length > 0) {
        selectedId.value = list[0].id;
      }
    } catch (error) {
      showToast(String(error), { title: "加载 Dot 账号失败", kind: "error" });
    } finally {
      loading.value = false;
    }
  }

  async function refreshMcpContext() {
    const [statusRes, configRes, passRes] = await Promise.allSettled([
      getGlobalGatewayStatus(),
      getGlobalGatewayConfig(),
      getSharedSecret("oauth_password"),
    ]);
    if (statusRes.status === "fulfilled") gatewayStatus.value = statusRes.value;
    if (configRes.status === "fulfilled") gatewayConfig.value = configRes.value;
    if (passRes.status === "fulfilled") oauthPasscode.value = passRes.value ?? "";
  }

  async function saveAccount(editingId: string | null, input: DotAccountInput): Promise<DotAccountView> {
    busy.value = true;
    try {
      const saved = editingId
        ? await updateDotAccount(editingId, input)
        : await createDotAccount(input);
      upsertAccount(saved);
      selectedId.value = saved.id;
      showToast(editingId ? `已更新账号「${saved.name}」` : `已创建隔离账号「${saved.name}」`, {
        kind: "success",
      });
      return saved;
    } finally {
      busy.value = false;
    }
  }

  async function removeAccount(id: string, removeProfileData: boolean) {
    busy.value = true;
    try {
      await deleteDotAccount(id, removeProfileData);
      accounts.value = accounts.value.filter((item) => item.id !== id);
      if (selectedId.value === id) {
        selectedId.value = accounts.value[0]?.id ?? null;
      }
      showToast(removeProfileData ? "已删除账号并清理本地隔离数据" : "已移除账号配置", {
        kind: "success",
      });
    } finally {
      busy.value = false;
    }
  }

  async function activateEmbedded(id: string, bounds: DotWebviewBounds) {
    selectedId.value = id;
    const view = await activateDotWebview(id, bounds);
    accounts.value = accounts.value.map((item) => {
      if (item.id === view.id) return view;
      if (item.status === "active") return { ...item, status: "background" };
      return item;
    });
    return view;
  }

  async function syncBounds(id: string, bounds: DotWebviewBounds) {
    await resizeDotWebview(id, bounds);
  }

  async function hideEmbedded() {
    await hideAllDotWebviews();
    accounts.value = accounts.value.map((item) =>
      item.status === "active" ? { ...item, status: "background" } : item,
    );
  }

  async function popout(id: string) {
    busy.value = true;
    try {
      const view = await popoutDotWebview(id);
      upsertAccount(view);
      showToast(`已在独立窗口打开「${view.name}」`, { kind: "success" });
    } catch (error) {
      showToast(String(error), { title: "弹出独立窗口失败", kind: "error" });
    } finally {
      busy.value = false;
    }
  }

  async function hibernate(id: string) {
    busy.value = true;
    try {
      const view = await hibernateDotWebview(id);
      upsertAccount(view);
      showToast(`已休眠「${view.name}」，内存已释放（登录态保留在磁盘）`, { kind: "success" });
    } catch (error) {
      showToast(String(error), { title: "休眠失败", kind: "error" });
    } finally {
      busy.value = false;
    }
  }

  async function navigate(id: string, target: string) {
    try {
      await navigateDotWebview(id, target);
    } catch (error) {
      showToast(String(error), { title: "页面跳转失败", kind: "error" });
    }
  }

  async function reload(id: string) {
    try {
      await reloadDotWebview(id);
    } catch (error) {
      showToast(String(error), { title: "刷新失败", kind: "error" });
    }
  }

  async function importAuth(id: string, raw: string) {
    busy.value = true;
    try {
      const res = await importDotAccountAuth(id, raw);
      upsertAccount(res.account);
      const detail =
        res.cookieCount > 0 && res.hasAccessToken
          ? `已注入 ${res.cookieCount} 条 Cookie + Access Token`
          : res.cookieCount > 0
            ? `已注入 ${res.cookieCount} 条 Session Cookie`
            : "已导入 Access Token (AT)";
      showToast(`${detail}，正在加载 Dot 页面…`, { kind: "success" });
      return res;
    } finally {
      busy.value = false;
    }
  }

  async function clearAuth(id: string) {
    busy.value = true;
    try {
      const view = await clearDotAccountAuth(id);
      upsertAccount(view);
      showToast("已清除导入的 AT / Session 凭据", { kind: "success" });
      return view;
    } finally {
      busy.value = false;
    }
  }

  return {
    accounts,
    presets,
    selectedId,
    selectedAccount,
    loading,
    busy,
    gatewayStatus,
    gatewayConfig,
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
  };
}
