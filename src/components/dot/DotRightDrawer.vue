<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  Bot,
  Check,
  ChevronLeft,
  Clock,
  Download,
  FileCode2,
  Globe,
  ImagePlus,
  ListTodo,
  LoaderCircle,
  MoreHorizontal,
  Paperclip,
  Pause,
  Play,
  PlugZap,
  RefreshCw,
  Reply,
  Search,
  Sparkles,
  Trash2,
  X,
} from "@lucide/vue";
import DotDropdownSelect, {
  type DotDropdownOption,
} from "$src/components/dot/DotDropdownSelect.vue";
import {
  deleteDotActivityTopic,
  deleteDotAutomation,
  getDotActivityTopicDetail,
  listDotWorkspaceChanges,
  setDotAutomationEnabled,
  type DotActivityTopicDetailView,
  type DotActivityTopicView,
  type DotAutomationView,
  type DotEnvironmentStatusView,
  type DotLibraryFileView,
  type DotWorkspaceChangeEntry,
  type OfficialDotInfo,
} from "$lib/api/dot-accounts";
import { listWorkspaces } from "$lib/api/workspaces";
import type { WorkspaceProfile } from "$lib/types";
import {
  dotDateGroupLabel,
  dotTopicStatusColorClass,
  dotTopicStatusLabel,
  formatDotEnvStatus,
  formatDotFileBadge,
  formatDotFileSize,
  formatDotShortDate,
  formatDotStepTime,
} from "$lib/dot/formatters";
import { renderDotMarkdown } from "$lib/dot/render-markdown";
import { showToast } from "$lib/stores/toast";

const props = defineProps<{
  open: boolean;
  drawerTab: "activity" | "automations" | "files" | "customize";
  narrow: boolean;
  accountId: string;
  accountName: string;
  activeDot: OfficialDotInfo | null;
  envStatus: DotEnvironmentStatusView | null;
  activityTopics: DotActivityTopicView[];
  activityLoading: boolean;
  automations: DotAutomationView[];
  automationsLoading: boolean;
  libraryFiles: DotLibraryFileView[];
  libraryFilesLoading: boolean;
  customConnectorCount: number;
  previewFileId: string | null;
  cloudBrowserOpen: boolean;
  downloadingFileId: string | null;
  wsPreviewRelPath: string | null;
}>();

const emit = defineEmits<{
  close: [];
  selectTab: [tab: "activity" | "automations" | "files" | "customize"];
  "update:activityTopics": [list: DotActivityTopicView[]];
  "update:automations": [list: DotAutomationView[]];
  followUpTopic: [topic: DotActivityTopicView];
  seedNewAutomation: [];
  openFilePreview: [file: DotLibraryFileView];
  downloadLibraryFile: [file: DotLibraryFileView];
  openCloudBrowser: [];
  openInstructions: [];
  openPluginManager: [];
  openWorkspacePreview: [workspacePath: string, entry: DotWorkspaceChangeEntry];
  attachWorkspaceFile: [workspacePath: string, relativePath: string];
}>();

const activityFilter = ref<"all" | "in_progress" | "needs_attention" | "complete">("all");
const hideScheduled = ref(false);
const selectedTopicDetail = ref<DotActivityTopicDetailView | null>(null);
const topicDetailLoading = ref(false);
const topicDetailMenuOpen = ref(false);
const deletingTopic = ref(false);
const automationBusyId = ref<string | null>(null);

const filesSubTab = ref<"cloud" | "workspace">("cloud");
const fileFilter = ref<"all" | "docs" | "images">("all");
const fileSearchQuery = ref("");

const wsChangesList = ref<WorkspaceProfile[]>([]);
const wsChangesPath = ref("");
const wsChangesEntries = ref<DotWorkspaceChangeEntry[]>([]);
const wsChangesLoading = ref(false);

const activityFilterOptions: DotDropdownOption[] = [
  { value: "all", label: "全部活动" },
  { value: "in_progress", label: "进行中" },
  { value: "needs_attention", label: "待处理" },
  { value: "complete", label: "已完成" },
];

function handleActivityFilterChange(val: string) {
  if (val === "all" || val === "in_progress" || val === "needs_attention" || val === "complete") {
    activityFilter.value = val;
  }
}

const filteredTopics = computed(() =>
  props.activityTopics.filter((t) => {
    if (hideScheduled.value && t.isScheduled) return false;
    if (activityFilter.value === "all") return true;
    const st = t.status.toLowerCase();
    if (activityFilter.value === "in_progress") return st === "in_progress" || st === "running" || t.isShimmering;
    if (activityFilter.value === "needs_attention") return st.includes("attention") || st === "blocked";
    return st === "complete" || st === "completed";
  }),
);

const groupedTopics = computed(() => {
  const groups: Array<{ label: string; items: DotActivityTopicView[] }> = [];
  for (const t of filteredTopics.value) {
    const label = dotDateGroupLabel(t.lastActivityAt || t.createdAt);
    const existing = groups.find((g) => g.label === label);
    if (existing) existing.items.push(t);
    else groups.push({ label, items: [t] });
  }
  return groups;
});

const filteredLibraryFiles = computed(() => {
  const q = fileSearchQuery.value.trim().toLowerCase();
  return props.libraryFiles.filter((f) => {
    if (q && !f.name.toLowerCase().includes(q)) return false;
    if (fileFilter.value === "all") return true;
    const isImg = f.category === "image" || f.mimeType.startsWith("image/");
    return fileFilter.value === "images" ? isImg : !isImg;
  });
});

const outputDocuments = computed(() =>
  props.libraryFiles.filter((f) => !(f.category === "image" || f.mimeType.startsWith("image/"))),
);

const wsChangesDropdownOptions = computed<DotDropdownOption[]>(() =>
  wsChangesList.value.map((w) => ({
    value: w.path,
    label: w.name,
    subtitle: w.path,
    iconKind: "file",
  })),
);

async function openTopicDetail(topic: DotActivityTopicView) {
  topicDetailMenuOpen.value = false;
  selectedTopicDetail.value = { topic, steps: [] };
  topicDetailLoading.value = true;
  try {
    selectedTopicDetail.value = await getDotActivityTopicDetail(
      props.accountId,
      props.activeDot?.id ?? null,
      topic.id,
    );
  } catch (error) {
    showToast(String(error), { title: "读取活动详情失败", kind: "error" });
  } finally {
    topicDetailLoading.value = false;
  }
}

function closeTopicDetail() {
  selectedTopicDetail.value = null;
  topicDetailMenuOpen.value = false;
}

async function handleDeleteTopic(topic: DotActivityTopicView) {
  if (deletingTopic.value) return;
  deletingTopic.value = true;
  try {
    await deleteDotActivityTopic(props.accountId, props.activeDot?.id ?? null, topic.id);
    emit(
      "update:activityTopics",
      props.activityTopics.filter((t) => t.id !== topic.id),
    );
    closeTopicDetail();
    showToast(`已删除活动「${topic.title}」`, { kind: "success" });
  } catch (error) {
    showToast(String(error), { title: "删除活动失败", kind: "error" });
  } finally {
    deletingTopic.value = false;
  }
}

async function handleToggleAutomation(auto: DotAutomationView) {
  if (automationBusyId.value) return;
  automationBusyId.value = auto.id;
  try {
    await setDotAutomationEnabled(
      props.accountId,
      props.activeDot?.id ?? null,
      auto.id,
      !auto.isEnabled,
    );
    emit(
      "update:automations",
      props.automations.map((a) => (a.id === auto.id ? { ...a, isEnabled: !auto.isEnabled } : a)),
    );
    showToast(auto.isEnabled ? `已暂停定时任务「${auto.title}」` : `已恢复定时任务「${auto.title}」`, {
      kind: "success",
    });
  } catch (error) {
    showToast(String(error), { title: "更新定时任务状态失败", kind: "error" });
  } finally {
    automationBusyId.value = null;
  }
}

async function handleDeleteAutomation(auto: DotAutomationView) {
  if (automationBusyId.value) return;
  automationBusyId.value = auto.id;
  try {
    await deleteDotAutomation(props.accountId, props.activeDot?.id ?? null, auto.id);
    emit(
      "update:automations",
      props.automations.filter((a) => a.id !== auto.id),
    );
    showToast(`已删除定时任务「${auto.title}」`, { kind: "success" });
  } catch (error) {
    showToast(String(error), { title: "删除定时任务失败", kind: "error" });
  } finally {
    automationBusyId.value = null;
  }
}

async function loadWorkspaceChangesList() {
  wsChangesLoading.value = true;
  try {
    if (!wsChangesList.value.length) {
      wsChangesList.value = await listWorkspaces();
    }
    if (!wsChangesPath.value && wsChangesList.value.length > 0) {
      wsChangesPath.value = wsChangesList.value[0].path;
    }
    if (!wsChangesPath.value.trim()) {
      wsChangesEntries.value = [];
      return;
    }
    wsChangesEntries.value = await listDotWorkspaceChanges(wsChangesPath.value.trim());
  } catch (error) {
    showToast(String(error), { title: "扫描工作区改动失败", kind: "error" });
  } finally {
    wsChangesLoading.value = false;
  }
}

watch(wsChangesPath, () => {
  if (props.open && props.drawerTab === "files" && filesSubTab.value === "workspace") {
    void loadWorkspaceChangesList();
  }
});

watch(filesSubTab, (tab) => {
  if (tab === "workspace") void loadWorkspaceChangesList();
});

watch(
  () => props.accountId,
  () => {
    closeTopicDetail();
  },
);
</script>

<template>
  <aside
    v-if="open"
    class="flex shrink-0 flex-col border-l border-[var(--ui-line)] bg-[var(--ui-surface)] transition-[width]"
    :class="narrow ? 'w-64' : 'w-80'"
  >
    <div class="flex items-center gap-2 border-b border-[var(--ui-line)] px-3 py-2">
      <div class="grid flex-1 grid-cols-4 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-0.5 text-[11px]">
        <button
          type="button"
          class="rounded-lg px-1.5 py-1 font-medium transition"
          :class="drawerTab === 'activity' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
          @click="emit('selectTab', 'activity')"
        >
          活动
        </button>
        <button
          type="button"
          class="rounded-lg px-1.5 py-1 font-medium transition"
          :class="drawerTab === 'automations' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
          @click="emit('selectTab', 'automations')"
        >
          定时{{ automations.length ? ` (${automations.length})` : "" }}
        </button>
        <button
          type="button"
          class="rounded-lg px-1.5 py-1 font-medium transition"
          :class="drawerTab === 'files' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
          @click="emit('selectTab', 'files')"
        >
          文件
        </button>
        <button
          type="button"
          class="rounded-lg px-1.5 py-1 font-medium transition"
          :class="drawerTab === 'customize' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
          @click="emit('selectTab', 'customize')"
        >
          设置
        </button>
      </div>
      <button type="button" class="ui-icon-button h-7 w-7 shrink-0" title="收起侧栏" @click="emit('close')">
        <X :size="13" />
      </button>
    </div>

    <!-- Tab 1: Activity & Detail Timeline -->
    <div v-if="drawerTab === 'activity'" class="flex min-h-0 flex-1 flex-col">
      <div v-if="selectedTopicDetail" class="flex min-h-0 flex-1 flex-col">
        <div class="relative flex items-center justify-between border-b border-[var(--ui-line)] px-2.5 py-2">
          <button type="button" class="ui-icon-button h-7 w-7" title="返回活动列表" @click="closeTopicDetail">
            <ChevronLeft :size="15" />
          </button>
          <span class="flex h-8 w-8 items-center justify-center rounded-xl bg-[var(--ui-surface-subtle)] text-base">
            {{ selectedTopicDetail.topic.emoji || "🤖" }}
          </span>
          <div class="flex items-center gap-1">
            <button
              type="button"
              class="ui-icon-button h-7 w-7"
              title="针对此活动继续追问"
              @click="emit('followUpTopic', selectedTopicDetail.topic)"
            >
              <Reply :size="13.5" />
            </button>
            <div class="relative">
              <button
                type="button"
                class="ui-icon-button h-7 w-7"
                title="更多操作"
                @click="topicDetailMenuOpen = !topicDetailMenuOpen"
              >
                <MoreHorizontal :size="14" />
              </button>
              <div v-if="topicDetailMenuOpen" class="fixed inset-0 z-30" @click="topicDetailMenuOpen = false" />
              <div
                v-if="topicDetailMenuOpen"
                class="dot-drawer-popover absolute right-0 top-full z-40 mt-1 w-36 rounded-xl border border-[var(--ui-line-strong)] p-1 text-xs shadow-2xl"
              >
                <button
                  type="button"
                  class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[var(--ui-danger)] hover:bg-[var(--ui-danger-soft)]"
                  :disabled="deletingTopic"
                  @click="handleDeleteTopic(selectedTopicDetail.topic)"
                >
                  <Trash2 :size="13" />
                  <span>{{ deletingTopic ? "删除中…" : "删除活动" }}</span>
                </button>
              </div>
            </div>
          </div>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto p-3.5 text-xs">
          <div class="text-center">
            <h3 class="text-sm font-semibold text-[var(--ui-text)]">{{ selectedTopicDetail.topic.title }}</h3>
            <p class="mt-1 inline-flex items-center gap-1 text-[11px]" :class="dotTopicStatusColorClass(selectedTopicDetail.topic)">
              <span>{{ dotTopicStatusLabel(selectedTopicDetail.topic) }}</span>
              <Clock v-if="selectedTopicDetail.topic.isScheduled" :size="11.5" title="定时任务" />
            </p>
          </div>
          <p
            v-if="selectedTopicDetail.topic.description"
            class="mt-3 rounded-xl bg-[var(--ui-surface-subtle)] p-2.5 text-[11.5px] leading-relaxed text-[var(--ui-text-secondary)]"
          >
            {{ selectedTopicDetail.topic.description }}
          </p>
          <div class="mt-4 border-t border-[var(--ui-line)] pt-3.5">
            <p class="mb-3 text-xs font-semibold text-[var(--ui-text)]">进度</p>
            <div v-if="topicDetailLoading && !selectedTopicDetail.steps.length" class="flex items-center gap-2 py-4 text-[11.5px] text-[var(--ui-text-muted)]">
              <LoaderCircle :size="14" class="animate-spin text-[var(--ui-accent)]" />
              <span>正在加载进度时间线…</span>
            </div>
            <div v-else-if="selectedTopicDetail.steps.length" class="relative space-y-4 pl-6">
              <span class="pointer-events-none absolute bottom-2 left-[9px] top-2 w-px bg-[var(--ui-line-strong)]" />
              <div v-for="step in selectedTopicDetail.steps" :key="step.id" class="relative">
                <span
                  class="absolute -left-6 top-0.5 flex h-[19px] w-[19px] items-center justify-center rounded-full border"
                  :class="
                    step.status === 'complete' || step.status === 'completed' || step.isStart
                      ? 'border-[var(--ui-accent)] bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]'
                      : 'border-[var(--ui-accent)] bg-[var(--ui-surface)] text-[var(--ui-accent)]'
                  "
                >
                  <Check v-if="step.status === 'complete' || step.status === 'completed' || step.isStart" :size="11" />
                  <LoaderCircle v-else :size="10.5" class="animate-spin" />
                </span>
                <p class="font-medium leading-snug text-[var(--ui-text)]">{{ step.title }}</p>
                <div
                  v-if="step.description"
                  class="dot-md mt-1 text-[11.5px] leading-relaxed text-[var(--ui-text-secondary)]"
                  v-html="renderDotMarkdown(step.description)"
                />
                <p v-if="step.timestamp" class="mt-1 text-[10.5px] text-[var(--ui-text-muted)]">
                  {{ formatDotStepTime(step.timestamp) }}
                </p>
              </div>
            </div>
            <p v-else class="py-3 text-[11.5px] text-[var(--ui-text-muted)]">暂无更多进度节点。</p>
          </div>
        </div>
      </div>

      <template v-else>
        <div class="flex items-center gap-1.5 border-b border-[var(--ui-line)] px-3 py-2 text-[11px]">
          <DotDropdownSelect
            class="min-w-0 flex-1"
            :model-value="activityFilter"
            :options="activityFilterOptions"
            aria-label="筛选活动状态"
            menu-width-class="w-44"
            trigger-class="h-7 rounded-lg bg-[var(--ui-surface-subtle)]"
            @update:model-value="handleActivityFilterChange"
          />
          <button
            type="button"
            class="h-7 shrink-0 rounded-lg border px-2 text-[11px] transition"
            :class="
              hideScheduled
                ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]'
                : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'
            "
            title="隐藏定时任务"
            @click="hideScheduled = !hideScheduled"
          >
            隐藏定时
          </button>
          <button type="button" class="ui-icon-button h-7 w-7 shrink-0" title="刷新活动列表" @click="emit('selectTab', 'activity')">
            <RefreshCw :size="12" :class="{ 'animate-spin': activityLoading }" />
          </button>
        </div>

        <div class="min-h-0 flex-1 space-y-3 overflow-y-auto p-3">
          <div v-if="!filteredTopics.length" class="py-8 text-center text-xs text-[var(--ui-text-muted)]">
            <ListTodo :size="20" class="mx-auto mb-1.5 opacity-60" />
            <p>{{ activityLoading ? "同步活动中…" : "暂无符合筛选条件的 Dot 活动" }}</p>
          </div>
          <div v-for="group in groupedTopics" :key="group.label" class="space-y-2">
            <p class="px-1 text-[11px] font-medium text-[var(--ui-text-muted)]">{{ group.label }}</p>
            <button
              v-for="topic in group.items"
              :key="topic.id"
              type="button"
              class="flex w-full items-start gap-2.5 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-2.5 text-left text-xs transition hover:border-[var(--ui-line-strong)] hover:bg-[var(--ui-surface-hover)]"
              @click="openTopicDetail(topic)"
            >
              <span class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-[var(--ui-surface)] text-base">
                {{ topic.emoji || "🤖" }}
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5">
                  <p class="truncate font-semibold text-[var(--ui-text)]">{{ topic.title }}</p>
                  <Clock v-if="topic.isScheduled" :size="12.5" class="shrink-0 text-[var(--ui-text-muted)]" title="定时任务" />
                </div>
                <p class="mt-0.5 line-clamp-2 text-[11px] text-[var(--ui-text-secondary)]">
                  <span class="font-medium" :class="dotTopicStatusColorClass(topic)">{{ dotTopicStatusLabel(topic) }}</span>
                  <span v-if="topic.description"> · {{ topic.description }}</span>
                </p>
                <p v-if="topic.scheduledLabel" class="mt-0.5 text-[10px] text-[var(--ui-text-muted)]">
                  定时：{{ topic.scheduledLabel }}
                </p>
              </div>
            </button>
          </div>
        </div>
      </template>
    </div>

    <!-- Tab 2: Automations -->
    <div v-else-if="drawerTab === 'automations'" class="flex min-h-0 flex-1 flex-col">
      <div class="flex items-center justify-between gap-2 border-b border-[var(--ui-line)] px-3 py-2 text-[11px]">
        <span class="font-medium text-[var(--ui-text-secondary)]">Dot 定时任务 ({{ automations.length }})</span>
        <div class="flex items-center gap-1">
          <button
            type="button"
            class="rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2 py-1 text-[11px] text-[var(--ui-accent)] hover:border-[var(--ui-accent)]"
            @click="emit('seedNewAutomation')"
          >
            + 新建
          </button>
          <button type="button" class="ui-icon-button h-7 w-7" title="刷新定时任务" @click="emit('selectTab', 'automations')">
            <RefreshCw :size="12" :class="{ 'animate-spin': automationsLoading }" />
          </button>
        </div>
      </div>
      <div class="min-h-0 flex-1 space-y-2 overflow-y-auto p-3 text-xs">
        <div v-if="!automations.length" class="py-8 text-center text-[var(--ui-text-muted)]">
          <Clock :size="20" class="mx-auto mb-1.5 opacity-60" />
          <p>{{ automationsLoading ? "正在同步定时任务…" : "当前没有活跃的定时任务" }}</p>
          <p class="mt-1 text-[11px]">点击右上角「+ 新建」或直接对 Dot 说定时要求即可创建。</p>
        </div>
        <div v-for="auto in automations" :key="auto.id" class="rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-2.5">
          <div class="flex items-start justify-between gap-2">
            <div class="min-w-0 flex-1">
              <p class="truncate font-semibold text-[var(--ui-text)]">{{ auto.title }}</p>
              <p v-if="auto.cadenceLabel" class="mt-0.5 text-[10.5px] text-[var(--ui-accent)]">{{ auto.cadenceLabel }}</p>
              <p v-if="auto.nextRunAt" class="mt-0.5 text-[10.5px] text-[var(--ui-text-muted)]">
                下次运行：{{ formatDotStepTime(auto.nextRunAt) }}
              </p>
            </div>
            <span
              class="shrink-0 rounded-full px-1.5 py-0.5 text-[10px]"
              :class="auto.isEnabled ? 'bg-[var(--ui-success-soft)] text-[var(--ui-success)]' : 'bg-[var(--ui-surface)] text-[var(--ui-text-muted)]'"
            >
              {{ auto.isEnabled ? "已启用" : "已暂停" }}
            </span>
          </div>
          <p v-if="auto.prompt" class="mt-1.5 line-clamp-2 text-[11px] text-[var(--ui-text-secondary)]">{{ auto.prompt }}</p>
          <div class="mt-2 flex items-center justify-end gap-1.5 border-t border-[var(--ui-line)]/60 pt-2">
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 py-0.5 text-[11px] text-[var(--ui-text-secondary)] hover:text-[var(--ui-text)]"
              :disabled="automationBusyId === auto.id"
              @click="handleToggleAutomation(auto)"
            >
              <Pause v-if="auto.isEnabled" :size="11" />
              <Play v-else :size="11" />
              <span>{{ auto.isEnabled ? "暂停" : "恢复" }}</span>
            </button>
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 py-0.5 text-[11px] text-[var(--ui-danger)] hover:bg-[var(--ui-danger-soft)]"
              :disabled="automationBusyId === auto.id"
              @click="handleDeleteAutomation(auto)"
            >
              <Trash2 :size="11" />
              <span>删除</span>
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Tab 3: Cloud Files & Local Workspace Changes -->
    <div v-else-if="drawerTab === 'files'" class="flex min-h-0 flex-1 flex-col">
      <div class="space-y-1.5 border-b border-[var(--ui-line)] px-3 py-2">
        <div class="grid grid-cols-2 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-0.5 text-[11px]">
          <button
            type="button"
            class="rounded-md py-1 text-center font-medium transition"
            :class="filesSubTab === 'cloud' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
            @click="filesSubTab = 'cloud'"
          >
            云端文件
          </button>
          <button
            type="button"
            class="rounded-md py-1 text-center font-medium transition"
            :class="filesSubTab === 'workspace' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
            @click="filesSubTab = 'workspace'"
          >
            本地工作区
          </button>
        </div>

        <template v-if="filesSubTab === 'cloud'">
          <div class="flex items-center justify-between gap-2">
            <div class="grid flex-1 grid-cols-3 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-0.5 text-[11px]">
              <button
                v-for="[key, label] in [['all', '全部'], ['docs', '文档 / PDF'], ['images', '图片']] as const"
                :key="key"
                type="button"
                class="rounded-md py-0.5 text-center transition"
                :class="fileFilter === key ? 'bg-[var(--ui-accent-soft)] font-medium text-[var(--ui-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
                @click="fileFilter = key"
              >
                {{ label }}
              </button>
            </div>
            <button type="button" class="ui-icon-button h-7 w-7 shrink-0" title="刷新文件列表" @click="emit('selectTab', 'files')">
              <RefreshCw :size="12" :class="{ 'animate-spin': libraryFilesLoading }" />
            </button>
          </div>
          <div class="flex items-center gap-1.5 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2 py-1 focus-within:border-[var(--ui-accent)]">
            <Search :size="12" class="shrink-0 text-[var(--ui-text-muted)]" />
            <input
              v-model="fileSearchQuery"
              type="text"
              placeholder="搜索文件名…"
              class="min-w-0 flex-1 bg-transparent text-[11.5px] text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
            />
            <button v-if="fileSearchQuery" type="button" class="text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]" @click="fileSearchQuery = ''">
              <X :size="11.5" />
            </button>
          </div>
        </template>

        <template v-else>
          <div class="flex items-center gap-1.5">
            <DotDropdownSelect
              v-if="wsChangesDropdownOptions.length"
              v-model="wsChangesPath"
              :options="wsChangesDropdownOptions"
              aria-label="选择本地工作区"
              menu-width-class="w-60"
              class="min-w-0 flex-1"
            />
            <input
              v-else
              v-model="wsChangesPath"
              type="text"
              placeholder="本地目录（如 D:\Projects\my-app）"
              class="h-7 min-w-0 flex-1 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2 font-mono text-[11px] text-[var(--ui-text)] outline-none"
              @keydown.enter.prevent="loadWorkspaceChangesList"
            />
            <button type="button" class="ui-icon-button h-7 w-7 shrink-0" title="刷新本地工作区改动与最近文件" @click="loadWorkspaceChangesList">
              <RefreshCw :size="12" :class="{ 'animate-spin': wsChangesLoading }" />
            </button>
          </div>
        </template>
      </div>

      <div v-if="filesSubTab === 'cloud'" class="min-h-0 flex-1 space-y-2 overflow-y-auto p-3">
        <div v-if="!filteredLibraryFiles.length" class="py-8 text-center text-xs text-[var(--ui-text-muted)]">
          {{ libraryFilesLoading ? "正在同步官方文件列表…" : "暂无文件" }}
        </div>
        <div
          v-for="file in filteredLibraryFiles"
          :key="file.id"
          class="flex cursor-pointer items-center justify-between gap-2 rounded-xl border p-2.5 text-xs transition"
          :class="
            previewFileId === file.id
              ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)]'
              : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] hover:border-[var(--ui-line-strong)]'
          "
          @click="emit('openFilePreview', file)"
        >
          <div class="flex min-w-0 flex-1 items-start gap-2">
            <ImagePlus v-if="file.category === 'image' || file.mimeType.startsWith('image/')" :size="15" class="mt-0.5 shrink-0 text-[var(--ui-accent)]" />
            <FileCode2 v-else :size="15" class="mt-0.5 shrink-0 text-[var(--ui-danger)]" />
            <div class="min-w-0 flex-1">
              <p class="truncate font-medium text-[var(--ui-text)]" :title="file.name">{{ file.name }}</p>
              <p class="mt-0.5 flex items-center gap-1.5 text-[10.5px] text-[var(--ui-text-muted)]">
                <span class="rounded bg-[var(--ui-surface)] px-1 py-0.5 text-[9.5px] font-medium text-[var(--ui-text-secondary)]">
                  {{ formatDotFileBadge(file) }}
                </span>
                <span>{{ formatDotShortDate(file.updatedAt) }}</span>
                <span v-if="file.sizeBytes"> · {{ formatDotFileSize(file.sizeBytes) }}</span>
              </p>
            </div>
          </div>
          <button
            type="button"
            class="ui-icon-button h-7 w-7 shrink-0"
            title="下载到本地「下载」文件夹"
            :disabled="downloadingFileId === file.id"
            @click.stop="emit('downloadLibraryFile', file)"
          >
            <LoaderCircle v-if="downloadingFileId === file.id" :size="13" class="animate-spin text-[var(--ui-accent)]" />
            <Download v-else :size="13" />
          </button>
        </div>
      </div>

      <div v-else class="min-h-0 flex-1 space-y-1.5 overflow-y-auto p-3">
        <div v-if="wsChangesLoading && !wsChangesEntries.length" class="py-8 text-center text-xs text-[var(--ui-text-muted)]">
          正在扫描工作区改动…
        </div>
        <div v-else-if="!wsChangesEntries.length" class="py-8 text-center text-xs text-[var(--ui-text-muted)]">
          暂无本地工作区文件，可先在左侧添加项目工作区。
        </div>
        <div
          v-for="item in wsChangesEntries"
          :key="item.relativePath"
          class="flex cursor-pointer items-center justify-between gap-2 rounded-xl border px-2.5 py-2 transition"
          :class="
            wsPreviewRelPath === item.relativePath
              ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)]'
              : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] hover:border-[var(--ui-line-strong)]'
          "
          @click="emit('openWorkspacePreview', wsChangesPath.trim(), item)"
        >
          <div class="min-w-0 flex-1">
            <p class="truncate font-mono text-[11.5px] font-medium text-[var(--ui-text)]" :title="item.relativePath">
              {{ item.relativePath }}
            </p>
            <div class="mt-0.5 flex items-center gap-1.5 text-[10px] text-[var(--ui-text-muted)]">
              <span
                class="rounded px-1 py-0.2 font-mono font-semibold"
                :class="item.status === 'recent' ? 'bg-[var(--ui-surface)] text-[var(--ui-text-muted)]' : 'bg-[var(--ui-warning-soft)] text-[var(--ui-warning)]'"
              >
                {{ item.status === "recent" ? "最近" : item.status }}
              </span>
              <span v-if="item.isHtml" class="rounded bg-[var(--ui-accent-soft)] px-1 text-[var(--ui-accent)]">HTML 预览</span>
              <span v-else-if="item.isMarkdown" class="rounded bg-[var(--ui-surface)] px-1">MD</span>
              <span>{{ formatDotFileSize(item.sizeBytes) }}</span>
            </div>
          </div>
          <button
            type="button"
            class="ui-icon-button h-6.5 w-6.5 shrink-0"
            title="附带给 Dot"
            @click.stop="emit('attachWorkspaceFile', wsChangesPath.trim(), item.relativePath)"
          >
            <Paperclip :size="12" />
          </button>
        </div>
      </div>
    </div>

    <!-- Tab 4: Customize & Output Docs -->
    <div v-else class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3 text-xs">
      <div class="flex items-center gap-2.5 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3">
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]">
          <Bot :size="20" />
        </div>
        <div class="min-w-0 flex-1">
          <p class="truncate text-sm font-semibold text-[var(--ui-text)]">{{ activeDot?.displayName || accountName }}</p>
          <p class="mt-0.5 text-[11px] text-[var(--ui-text-muted)]">
            {{ envStatus?.isPaused || activeDot?.isPaused ? "状态：已暂停" : `状态：${formatDotEnvStatus(envStatus?.status || activeDot?.status)}` }}
          </p>
        </div>
      </div>

      <div class="space-y-1.5">
        <button
          type="button"
          class="flex w-full items-center justify-between rounded-xl border px-3 py-2.5 text-left transition"
          :class="
            cloudBrowserOpen
              ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)]'
              : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] hover:border-[var(--ui-line-strong)] hover:bg-[var(--ui-surface-hover)]'
          "
          @click="emit('openCloudBrowser')"
        >
          <span class="inline-flex items-center gap-2 font-medium text-[var(--ui-text)]">
            <Globe :size="14" class="text-[var(--ui-accent)]" />
            <span>Dot 云端浏览器</span>
          </span>
          <span class="text-[11px] text-[var(--ui-text-muted)]">
            {{ cloudBrowserOpen ? "已展开" : envStatus?.remoteDesktopStatus ? formatDotEnvStatus(envStatus.remoteDesktopStatus) : "打开" }}
          </span>
        </button>

        <button
          type="button"
          class="flex w-full items-center justify-between rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-2.5 text-left transition hover:border-[var(--ui-line-strong)] hover:bg-[var(--ui-surface-hover)]"
          @click="emit('openInstructions')"
        >
          <span class="inline-flex items-center gap-2 font-medium text-[var(--ui-text)]">
            <Sparkles :size="14" class="text-[var(--ui-accent)]" />
            <span>自定义指令</span>
          </span>
          <span class="text-[11px] text-[var(--ui-text-muted)]">编辑</span>
        </button>

        <button
          type="button"
          class="flex w-full items-center justify-between rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-2.5 text-left transition hover:border-[var(--ui-line-strong)] hover:bg-[var(--ui-surface-hover)]"
          @click="emit('openPluginManager')"
        >
          <span class="inline-flex items-center gap-2 font-medium text-[var(--ui-text)]">
            <PlugZap :size="14" class="text-[var(--ui-success)]" />
            <span>MCP 插件</span>
          </span>
          <span class="text-[11px] text-[var(--ui-text-muted)]">{{ customConnectorCount }} 已装</span>
        </button>
      </div>

      <div class="pt-1">
        <div class="mb-2 flex items-center justify-between">
          <span class="text-[11px] font-semibold text-[var(--ui-text-secondary)]">输出文档 ({{ outputDocuments.length }})</span>
          <button v-if="outputDocuments.length > 0" type="button" class="text-[11px] text-[var(--ui-accent)] hover:underline" @click="emit('selectTab', 'files')">
            查看全部
          </button>
        </div>
        <div v-if="!outputDocuments.length" class="rounded-xl border border-dashed border-[var(--ui-line)] p-3 text-center text-[11px] text-[var(--ui-text-muted)]">
          暂无输出文档
        </div>
        <div v-else class="space-y-1.5">
          <div
            v-for="doc in outputDocuments.slice(0, 6)"
            :key="doc.id"
            class="flex cursor-pointer items-center justify-between gap-2 rounded-xl border px-2.5 py-2 transition"
            :class="
              previewFileId === doc.id
                ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)]'
                : 'border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] hover:border-[var(--ui-line-strong)]'
            "
            @click="emit('openFilePreview', doc)"
          >
            <span class="inline-flex min-w-0 flex-1 items-center gap-1.5 truncate text-[11.5px] text-[var(--ui-text)]" :title="doc.name">
              <FileCode2 :size="13.5" class="shrink-0 text-[var(--ui-danger)]" />
              <span class="truncate">{{ doc.name }}</span>
            </span>
            <button
              type="button"
              class="ui-icon-button h-6 w-6 shrink-0"
              title="下载到本地"
              :disabled="downloadingFileId === doc.id"
              @click.stop="emit('downloadLibraryFile', doc)"
            >
              <LoaderCircle v-if="downloadingFileId === doc.id" :size="12" class="animate-spin text-[var(--ui-accent)]" />
              <Download v-else :size="12" />
            </button>
          </div>
        </div>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.dot-drawer-popover {
  background-color: #161b26;
  background-color: color-mix(in srgb, var(--ui-canvas, #141824) 94%, var(--ui-text, #ffffff) 6%);
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.58), 0 0 0 1px rgba(255, 255, 255, 0.06) inset;
}
:global([data-theme="light"]) .dot-drawer-popover {
  background-color: #ffffff;
  box-shadow: 0 16px 40px rgba(15, 23, 42, 0.16);
}
</style>
