<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import {
  Download,
  Monitor,
  Plus,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Square,
  Trash2,
} from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import GlassCard from "$src/components/ui/GlassCard.vue";
import SelectField from "$src/components/ui/SelectField.vue";
import StatusPill from "$src/components/ui/StatusPill.vue";
import ToggleSwitch from "$src/components/ui/ToggleSwitch.vue";
import {
  applyCuaDriverPolicy,
  emergencyStopCuaDriver,
  getCuaDriverStatus,
  installCuaDriver,
  listCuaRunningApps,
  type CuaDriverPolicyConfig,
  type CuaDriverStatusView,
  type CuaPermissionPreset,
  type CuaRunningAppItem,
} from "$lib/api/cua-driver";
import { showToast } from "$lib/stores/toast";

const props = withDefaults(
  defineProps<{
    compact?: boolean;
  }>(),
  { compact: false },
);

const emit = defineEmits<{
  statusChange: [status: CuaDriverStatusView];
}>();

const PRESET_OPTIONS = [
  { value: "observe_only", label: "仅查看屏幕与窗口（只读受限 · 最安全）" },
  { value: "bounded_apps", label: "仅限白名单应用操控（受限清单 · 推荐）" },
  { value: "standard", label: "标准桌面操控（可操作普通窗口，默认隔离已登录浏览器）" },
];

const EXPIRY_OPTIONS = [
  { value: "2h", label: "2 小时" },
  { value: "8h", label: "8 小时（推荐）" },
  { value: "24h", label: "24 小时" },
];

const EXPOSE_OPTIONS = [
  { value: "proxy", label: "精选置顶 + 按需代理（省 Token · 推荐）" },
  { value: "direct", label: "全部工具直接暴露（60+ 工具）" },
];

const status = ref<CuaDriverStatusView | null>(null);
const loading = ref(false);
const installing = ref(false);
const applying = ref(false);
const stopping = ref(false);
const appsLoading = ref(false);
const runningApps = ref<CuaRunningAppItem[]>([]);
const customExeInput = ref("");

const draft = ref<CuaDriverPolicyConfig>({
  enabled: false,
  preset: "observe_only",
  allowedApps: [],
  allowDesktopDisplay: true,
  allowClipboardText: false,
  grantExistingProfile: false,
  expiresAfter: "8h",
  exposeMode: "proxy",
});

const isRunning = computed(
  () => Boolean(status.value?.installed && status.value?.upstreamEnabled),
);

const presetSummary = computed(() => {
  const p = draft.value.preset;
  if (p === "observe_only") {
    return "受限清单（bounded）：只开放截图、窗口列表与控件树读取，所有点击、输入、快捷键均会被 Cua Driver 内核直接拒绝。";
  }
  if (p === "bounded_apps") {
    return "受限清单（bounded）：仅允许 AI 对下方白名单中的指定 .exe 应用执行后台点击与输入，其余窗口自动返回越权拒绝。";
  }
  return "标准模式（standard）：可操控普通桌面窗口，优先后台无干扰执行；遇到管理员窗口受 Windows UIPI 自动保护，已登录 Chrome 默认隔离。";
});

function syncDraftFromStatus(next: CuaDriverStatusView) {
  status.value = next;
  draft.value = {
    enabled: next.policy.enabled,
    preset: next.policy.preset,
    allowedApps: [...(next.policy.allowedApps ?? [])],
    allowDesktopDisplay: next.policy.allowDesktopDisplay,
    allowClipboardText: next.policy.allowClipboardText,
    grantExistingProfile: next.policy.grantExistingProfile,
    expiresAfter: next.policy.expiresAfter || "8h",
    exposeMode: next.policy.exposeMode || "proxy",
  };
  emit("statusChange", next);
}

async function refreshStatus() {
  loading.value = true;
  try {
    const next = await getCuaDriverStatus();
    syncDraftFromStatus(next);
  } catch (error) {
    showToast(String(error), { title: "读取 Cua Driver 状态失败", kind: "error" });
  } finally {
    loading.value = false;
  }
}

async function refreshRunningApps() {
  appsLoading.value = true;
  try {
    runningApps.value = await listCuaRunningApps();
  } catch (error) {
    showToast(String(error), { title: "读取运行中应用失败", kind: "error" });
  } finally {
    appsLoading.value = false;
  }
}

async function handleInstall() {
  if (installing.value) return;
  installing.value = true;
  try {
    const next = await installCuaDriver();
    syncDraftFromStatus(next);
    showToast(`已安装 ${next.version || "Cua Driver"}`, { kind: "success" });
  } catch (error) {
    showToast(String(error), { title: "安装 Cua Driver 失败", kind: "error" });
  } finally {
    installing.value = false;
  }
}

function toggleAllowedApp(executable: string) {
  const clean = executable.trim();
  if (!clean) return;
  if (draft.value.allowedApps.some((p) => p.toLowerCase() === clean.toLowerCase())) {
    draft.value.allowedApps = draft.value.allowedApps.filter(
      (p) => p.toLowerCase() !== clean.toLowerCase(),
    );
  } else {
    draft.value.allowedApps = [...draft.value.allowedApps, clean];
  }
}

function addCustomApp() {
  const clean = customExeInput.value.trim().replace(/^"|"$/g, "");
  if (!clean) return;
  if (!draft.value.allowedApps.some((p) => p.toLowerCase() === clean.toLowerCase())) {
    draft.value.allowedApps = [...draft.value.allowedApps, clean];
  }
  customExeInput.value = "";
}

function isAppAllowed(executable: string): boolean {
  return draft.value.allowedApps.some((p) => p.toLowerCase() === executable.toLowerCase());
}

async function handleApply(forceEnabled?: boolean) {
  if (applying.value) return;
  const nextPolicy: CuaDriverPolicyConfig = {
    ...draft.value,
    enabled: forceEnabled !== undefined ? forceEnabled : draft.value.enabled,
    preset: draft.value.preset as CuaPermissionPreset,
  };
  applying.value = true;
  try {
    const next = await applyCuaDriverPolicy(nextPolicy);
    syncDraftFromStatus(next);
    if (next.upstreamEnabled) {
      showToast(
        `Cua Driver 已开启并接入 Global MCP（${next.upstreamToolCount} 个工具就绪，Dot 刷新插件即可调用）`,
        { kind: "success", duration: 6000 },
      );
    } else {
      showToast("已保存策略并关闭 Cua Driver 桌面控制", { kind: "info" });
    }
  } catch (error) {
    showToast(String(error), { title: "应用 Cua Driver 策略失败", kind: "error" });
  } finally {
    applying.value = false;
  }
}

async function handleEmergencyStop() {
  if (stopping.value) return;
  stopping.value = true;
  try {
    const next = await emergencyStopCuaDriver();
    syncDraftFromStatus(next);
    showToast("已紧急撤销全部 Cua Driver 会话并断开桌面操控通道", { kind: "warning", duration: 5000 });
  } catch (error) {
    showToast(String(error), { title: "紧急停止失败", kind: "error" });
  } finally {
    stopping.value = false;
  }
}

onMounted(() => {
  void refreshStatus();
  void refreshRunningApps();
});
</script>

<template>
  <component :is="props.compact ? 'div' : GlassCard" :class="props.compact ? 'space-y-3' : ''">
    <div class="section-heading flex flex-wrap items-start justify-between gap-3">
      <div>
        <div class="flex items-center gap-2">
          <Monitor :size="16" class="text-[var(--ui-accent)]" />
          <h2 class="text-base font-semibold">Cua Driver · Windows 桌面操控与权限闸门</h2>
        </div>
        <p class="mt-1 text-xs leading-5 text-[var(--ui-text-muted)]">
          接入开源原生驱动 <code class="font-mono">cua-driver</code>（MIT），通过当前 Global MCP 隧道授权给 Dot / Codex；优先走 Windows UIA 后台操作不抢鼠标，按权限档位硬拦截越权调用。
        </p>
      </div>
      <div class="flex items-center gap-2">
        <StatusPill
          :status="isRunning ? (status?.upstreamConnected ? 'running' : 'warning') : 'stopped'"
          :label="
            !status?.installed
              ? '未安装'
              : isRunning
                ? status?.upstreamConnected
                  ? `已开启 · ${status.upstreamToolCount} 工具`
                  : '已注册 · 待连接'
                : '已关闭'
          "
        />
        <BaseButton variant="ghost" size="sm" :busy="loading" @click="refreshStatus">
          <RefreshCw :size="12.5" />
        </BaseButton>
      </div>
    </div>

    <div class="ui-inset mt-3 flex flex-wrap items-center justify-between gap-2 p-3 text-xs">
      <div class="min-w-0 flex-1">
        <template v-if="status?.installed">
          <p class="font-medium text-[var(--ui-text)]">
            已就绪：{{ status.version || "cua-driver" }}
          </p>
          <p class="mt-0.5 truncate font-mono text-[11px] text-[var(--ui-text-muted)]">
            {{ status.binaryPath }}
          </p>
        </template>
        <template v-else>
          <p class="font-medium text-[var(--ui-text)]">尚未检测到本机 cua-driver.exe</p>
          <p class="mt-0.5 text-[11px] text-[var(--ui-text-muted)]">
            免管理员一键下载官方签名二进制（不修改其它 IDE 配置、不设开机自启）。
          </p>
        </template>
      </div>
      <div class="flex shrink-0 items-center gap-2">
        <BaseButton
          v-if="!status?.installed"
          variant="primary"
          size="sm"
          :busy="installing"
          @click="handleInstall"
        >
          <Download :size="13" />
          <span>一键安装 Cua Driver</span>
        </BaseButton>
        <template v-else>
          <BaseButton
            v-if="isRunning"
            variant="secondary"
            size="sm"
            :busy="stopping"
            @click="handleEmergencyStop"
          >
            <Square :size="12" />
            <span>紧急停止</span>
          </BaseButton>
          <BaseButton
            v-if="isRunning"
            variant="ghost"
            size="sm"
            :busy="applying"
            @click="handleApply(false)"
          >
            关闭操控
          </BaseButton>
          <BaseButton
            v-else
            variant="primary"
            size="sm"
            :busy="applying"
            @click="handleApply(true)"
          >
            <ShieldCheck :size="13" />
            <span>开启并接入 MCP</span>
          </BaseButton>
        </template>
      </div>
    </div>

    <div v-if="status?.installed" class="ui-inset mt-3 space-y-3 p-3.5 text-xs">
      <div class="settings-two-col">
        <SelectField
          v-model="draft.preset"
          label="权限级别（核心安全闸门）"
          :options="PRESET_OPTIONS"
        />
        <SelectField
          v-if="draft.preset !== 'standard'"
          v-model="draft.expiresAfter"
          label="受限清单有效期"
          :options="EXPIRY_OPTIONS"
        />
        <SelectField
          v-else
          v-model="draft.exposeMode"
          label="MCP 工具暴露方式"
          :options="EXPOSE_OPTIONS"
        />
      </div>

      <p class="rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface)] px-3 py-2 text-[11.5px] leading-relaxed text-[var(--ui-text-secondary)]">
        {{ presetSummary }}
      </p>

      <div v-if="draft.preset === 'bounded_apps'" class="space-y-2 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface)] p-3">
        <div class="flex items-center justify-between gap-2">
          <strong class="text-xs text-[var(--ui-text)]">
            允许操控的应用白名单 ({{ draft.allowedApps.length }})
          </strong>
          <BaseButton variant="ghost" size="sm" :busy="appsLoading" @click="refreshRunningApps">
            <RefreshCw :size="11.5" />
            <span>刷新当前窗口</span>
          </BaseButton>
        </div>

        <div v-if="runningApps.length" class="flex flex-wrap gap-1.5">
          <button
            v-for="app in runningApps"
            :key="app.executable"
            type="button"
            class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] transition"
            :class="
              isAppAllowed(app.executable)
                ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] font-medium text-[var(--ui-text)]'
                : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)]'
            "
            :title="`${app.title}\n${app.executable}`"
            @click="toggleAllowedApp(app.executable)"
          >
            <span>{{ app.name }}</span>
          </button>
        </div>

        <div class="flex items-center gap-2">
          <input
            v-model="customExeInput"
            type="text"
            placeholder="手动添加绝对路径（如 C:\Windows\System32\notepad.exe）"
            class="h-8 min-w-0 flex-1 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 font-mono text-[11.5px] text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
            @keydown.enter.prevent="addCustomApp"
          />
          <BaseButton variant="secondary" size="sm" @click="addCustomApp">
            <Plus :size="12" />
            <span>添加</span>
          </BaseButton>
        </div>

        <div v-if="draft.allowedApps.length" class="space-y-1 pt-1">
          <div
            v-for="exe in draft.allowedApps"
            :key="exe"
            class="flex items-center justify-between gap-2 rounded-lg bg-[var(--ui-surface-subtle)] px-2.5 py-1 font-mono text-[11px] text-[var(--ui-text-secondary)]"
          >
            <span class="truncate">{{ exe }}</span>
            <button
              type="button"
              class="shrink-0 text-[var(--ui-danger)] hover:opacity-80"
              title="移出白名单"
              @click="toggleAllowedApp(exe)"
            >
              <Trash2 :size="12" />
            </button>
          </div>
        </div>
      </div>

      <div class="grid gap-2 sm:grid-cols-2">
        <ToggleSwitch
          v-if="draft.preset === 'bounded_apps'"
          v-model="draft.allowDesktopDisplay"
          label="允许全屏截图观察"
          description="关闭后仅允许观察白名单窗口内部，不暴露整个桌面画面。"
        />
        <ToggleSwitch
          v-if="draft.preset === 'bounded_apps'"
          v-model="draft.allowClipboardText"
          label="允许读写纯文本剪贴板"
          description="默认关闭，避免 AI 误读复制的密码或凭据。"
        />
        <ToggleSwitch
          v-if="draft.preset === 'standard'"
          v-model="draft.grantExistingProfile"
          label="允许接管已登录 Chrome"
          description="高风险开关：默认关闭以保护已登录账号，仅在明确需要复用登录态时开启。"
        />
        <SelectField
          v-if="draft.preset !== 'standard'"
          v-model="draft.exposeMode"
          label="MCP 工具暴露方式"
          :options="EXPOSE_OPTIONS"
        />
      </div>

      <div
        v-if="status.upstreamLastError"
        class="flex items-start gap-2 rounded-xl border border-[var(--ui-danger)]/40 bg-[var(--ui-danger-soft)] p-2.5 text-[11.5px] text-[var(--ui-danger)]"
      >
        <ShieldAlert :size="14" class="mt-0.5 shrink-0" />
        <span class="break-words">{{ status.upstreamLastError }}</span>
      </div>

      <div class="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--ui-line)]/70 pt-2.5">
        <span class="truncate font-mono text-[10.5px] text-[var(--ui-text-muted)]">
          工具前缀：cua__* · 清单：{{ status.manifestPath }}
        </span>
        <div class="flex items-center gap-2">
          <BaseButton
            variant="primary"
            size="sm"
            :busy="applying"
            @click="handleApply(true)"
          >
            {{ isRunning ? "更新权限并重启驱动" : "保存并开启桌面操控" }}
          </BaseButton>
        </div>
      </div>
    </div>
  </component>
</template>
