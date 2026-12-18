<script setup lang="ts">
import { ref, watch } from "vue";
import { CheckCircle2, PlugZap, Plus, RefreshCw, Trash2 } from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import {
  deleteDotConnectorLink,
  installDotMcpConnector,
  listDotConnectors,
  type DotConnectorView,
} from "$lib/api/dot-accounts";
import { getSharedSecret } from "$lib/api/secrets";
import { showToast } from "$lib/stores/toast";

const props = defineProps<{
  open: boolean;
  accountId: string;
  accountName: string;
  publicMcpUrl: string;
  connectors: DotConnectorView[];
  autoSyncTunnelEnabled: boolean;
  batchSyncingTunnel: boolean;
  rebindingConnectorId: string | null;
}>();

const emit = defineEmits<{
  close: [];
  "update:connectors": [list: DotConnectorView[]];
  "update:autoSyncTunnelEnabled": [val: boolean];
  syncAllTunnels: [];
  rebindConnector: [conn: DotConnectorView];
  testConnector: [conn: DotConnectorView];
}>();

const loading = ref(false);
const installing = ref(false);
const errorMsg = ref("");
const installName = ref("Coding Tools MCP");
const installDesc = ref("Local Coding Tools MCP Gateway");
const installUrl = ref("");
const installAuthMode = ref<"none" | "bearer">("bearer");
const installBearerToken = ref("");

async function handleInstall() {
  errorMsg.value = "";
  installing.value = true;
  try {
    const installed = await installDotMcpConnector({
      accountId: props.accountId,
      name: installName.value,
      description: installDesc.value,
      mcpUrl: installUrl.value,
      authMode: installAuthMode.value,
      bearerToken: installBearerToken.value,
    });
    showToast(`插件「${installed.name}」安装并连接成功！点击「@测试连接」即可验证`, {
      kind: "success",
      duration: 6000,
    });
    const fresh = await listDotConnectors(props.accountId).catch(() => [
      installed,
      ...props.connectors,
    ]);
    emit("update:connectors", fresh);
  } catch (error) {
    errorMsg.value = String(error);
  } finally {
    installing.value = false;
  }
}

async function handleDelete(conn: DotConnectorView) {
  try {
    await deleteDotConnectorLink(props.accountId, conn.linkId, conn.connectorId);
    emit(
      "update:connectors",
      props.connectors.filter((c) => c.linkId !== conn.linkId),
    );
    showToast(`已移除插件连接「${conn.name}」`, { kind: "success" });
  } catch (error) {
    showToast(String(error), { title: "移除插件失败", kind: "error" });
  }
}

watch(
  () => props.open,
  async (val) => {
    if (!val) return;
    errorMsg.value = "";
    installUrl.value = props.publicMcpUrl || installUrl.value;
    loading.value = true;
    try {
      const [list, bearer] = await Promise.all([
        listDotConnectors(props.accountId),
        getSharedSecret("bearer_token").catch(() => null),
      ]);
      emit("update:connectors", list);
      if (bearer && !installBearerToken.value) {
        installBearerToken.value = bearer;
      }
    } catch (error) {
      errorMsg.value = String(error);
    } finally {
      loading.value = false;
    }
  },
);
</script>

<template>
  <ModalDialog
    :open="open"
    :title="`官方 MCP 插件管理 · ${accountName}`"
    description="直接调用 ChatGPT 官方 /aip/connectors/mcp 接口为当前账号安装并连接 Coding Tools MCP，安装后点「@测试连接」即可在 Dot 房间中验证连通。"
    @close="emit('close')"
  >
    <div class="max-h-[68vh] space-y-4 overflow-y-auto pr-1">
      <div class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-2 text-xs">
        <label class="inline-flex cursor-pointer items-center gap-2 text-[var(--ui-text)]">
          <input
            :checked="autoSyncTunnelEnabled"
            type="checkbox"
            @change="emit('update:autoSyncTunnelEnabled', ($event.target as HTMLInputElement).checked)"
          />
          <span>临时隧道域名变更时自动静默同步所有已就绪 Dot 账号</span>
        </label>
        <BaseButton
          variant="secondary"
          size="sm"
          :busy="batchSyncingTunnel"
          :disabled="!publicMcpUrl"
          @click="emit('syncAllTunnels')"
        >
          <RefreshCw :size="12" />
          <span>全号立即同步</span>
        </BaseButton>
      </div>

      <form class="space-y-2.5 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3.5" @submit.prevent="handleInstall">
        <div class="flex items-center gap-1.5 text-xs font-semibold text-[var(--ui-text)]">
          <Plus :size="14" class="text-[var(--ui-accent)]" />
          <span>一键安装官方 MCP 插件</span>
        </div>
        <div class="grid grid-cols-2 gap-2">
          <div>
            <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]" for="mcp-inst-name">插件名称</label>
            <input
              id="mcp-inst-name"
              v-model="installName"
              type="text"
              required
              class="h-8 w-full rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
            />
          </div>
          <div>
            <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]" for="mcp-inst-auth">认证方式</label>
            <select
              id="mcp-inst-auth"
              v-model="installAuthMode"
              class="h-8 w-full rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
            >
              <option value="none">无认证（NONE）</option>
              <option value="bearer">Bearer Token（API_KEY）</option>
            </select>
          </div>
        </div>

        <div>
          <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]" for="mcp-inst-url">
            公网 MCP 地址（以 /mcp 结尾）
          </label>
          <input
            id="mcp-inst-url"
            v-model="installUrl"
            type="url"
            required
            placeholder="https://your-tunnel-domain/mcp"
            class="h-8 w-full rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
        </div>

        <div v-if="installAuthMode === 'bearer'">
          <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]" for="mcp-inst-token">Bearer Token</label>
          <input
            id="mcp-inst-token"
            v-model="installBearerToken"
            type="password"
            required
            placeholder="填写 Global MCP 的 Bearer Token"
            class="h-8 w-full rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
        </div>

        <p class="text-[11px] leading-relaxed text-[var(--ui-text-muted)]">
          提示：安装前请先在「连接 AI 客户端」启动 MCP 与公网隧道；免浏览器一键安装请将 Global MCP 认证设为 <strong>Bearer Token</strong>（推荐）或 <strong>无认证</strong>。
        </p>

        <p v-if="errorMsg" class="rounded-lg bg-[var(--ui-danger-soft)] px-2.5 py-1.5 text-[11px] text-[var(--ui-danger)]">
          {{ errorMsg }}
        </p>

        <div class="flex justify-end">
          <BaseButton variant="primary" size="sm" type="submit" :busy="installing">
            <PlugZap :size="13" />
            <span>安装并连接插件</span>
          </BaseButton>
        </div>
      </form>

      <div>
        <div class="mb-2 flex items-center justify-between">
          <span class="text-xs font-semibold text-[var(--ui-text)]">
            当前账号已连接插件 ({{ connectors.length }})
          </span>
          <span v-if="loading" class="text-[11px] text-[var(--ui-text-muted)]">加载中…</span>
        </div>

        <div class="space-y-1.5">
          <div
            v-for="conn in connectors"
            :key="conn.linkId || conn.connectorId"
            class="flex items-center justify-between gap-2 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-2 text-xs"
          >
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-1.5">
                <CheckCircle2 :size="13" class="shrink-0 text-[var(--ui-success)]" />
                <strong class="truncate text-[var(--ui-text)]">{{ conn.name }}</strong>
                <span
                  v-if="conn.isCustomMcp"
                  class="rounded-full bg-[var(--ui-success-soft)] px-1.5 py-0.5 text-[10px] text-[var(--ui-success)]"
                >
                  自定义 MCP
                </span>
              </div>
              <p class="mt-0.5 truncate font-mono text-[10.5px] text-[var(--ui-text-muted)]">
                {{ conn.baseUrl || conn.connectorId }} · {{ conn.authType }} · {{ conn.actions.length }} actions
              </p>
            </div>
            <div class="flex shrink-0 items-center gap-1">
              <BaseButton
                v-if="conn.isCustomMcp && publicMcpUrl && conn.baseUrl && conn.baseUrl.replace(/\/+$/, '') !== publicMcpUrl.replace(/\/+$/, '')"
                variant="primary"
                size="sm"
                :busy="rebindingConnectorId === conn.connectorId"
                @click="emit('rebindConnector', conn)"
              >
                <span>同步当前隧道</span>
              </BaseButton>
              <BaseButton variant="secondary" size="sm" @click="emit('testConnector', conn)">
                <span>@测试连接</span>
              </BaseButton>
              <button
                v-if="conn.isCustomMcp"
                type="button"
                class="ui-icon-button h-7 w-7 text-[var(--ui-danger)]"
                title="断开并移除该插件连接"
                @click="handleDelete(conn)"
              >
                <Trash2 :size="12.5" />
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </ModalDialog>
</template>
