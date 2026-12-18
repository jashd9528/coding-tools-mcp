<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { FileCode2, ImagePlus, RefreshCw, Search } from "@lucide/vue";
import DotDropdownSelect, {
  type DotDropdownOption,
} from "$src/components/dot/DotDropdownSelect.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import {
  listDotWorkspaceFiles,
  readDotWorkspaceFileUpload,
  type DotRoomUploadInput,
  type DotWorkspaceFileEntry,
} from "$lib/api/dot-accounts";
import { listWorkspaces } from "$lib/api/workspaces";
import type { WorkspaceProfile } from "$lib/types";
import { showToast } from "$lib/stores/toast";

const props = defineProps<{
  open: boolean;
}>();

const emit = defineEmits<{
  close: [];
  attached: [upload: DotRoomUploadInput, sizeBytes: number, relativePath: string];
}>();

const wsList = ref<WorkspaceProfile[]>([]);
const wsPath = ref("");
const wsQuery = ref("");
const wsFiles = ref<DotWorkspaceFileEntry[]>([]);
const loading = ref(false);
const attachingRelPath = ref<string | null>(null);

const dropdownOptions = computed<DotDropdownOption[]>(() =>
  wsList.value.map((w) => ({
    value: w.path,
    label: w.name,
    subtitle: w.path,
    iconKind: "file",
  })),
);

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

async function refreshFiles() {
  if (!wsPath.value.trim()) {
    wsFiles.value = [];
    return;
  }
  loading.value = true;
  try {
    wsFiles.value = await listDotWorkspaceFiles(
      wsPath.value.trim(),
      wsQuery.value.trim() || null,
      200,
    );
  } catch (error) {
    showToast(String(error), { title: "读取工作区文件失败", kind: "error" });
  } finally {
    loading.value = false;
  }
}

async function pickFile(entry: DotWorkspaceFileEntry) {
  if (!wsPath.value.trim() || attachingRelPath.value) return;
  attachingRelPath.value = entry.relativePath;
  try {
    const upload = await readDotWorkspaceFileUpload(wsPath.value.trim(), entry.relativePath);
    emit("attached", upload, entry.sizeBytes, entry.relativePath);
    emit("close");
  } catch (error) {
    showToast(String(error), { title: "附加工作区文件失败", kind: "error" });
  } finally {
    attachingRelPath.value = null;
  }
}

watch(
  () => props.open,
  async (isOpen) => {
    if (!isOpen) return;
    wsQuery.value = "";
    try {
      const list = await listWorkspaces();
      wsList.value = list;
      if (!wsPath.value && list.length > 0) {
        wsPath.value = list[0].path;
      }
      await refreshFiles();
    } catch (error) {
      showToast(String(error), { title: "获取工作区列表失败", kind: "error" });
    }
  },
);

watch(wsPath, () => {
  if (props.open) void refreshFiles();
});
</script>

<template>
  <ModalDialog
    :open="open"
    title="从本地工作区附带文件给 Dot"
    description="直接检索已连接的本地项目源码或文档并附加到当前消息，免去系统文件弹窗层层翻找。"
    @close="emit('close')"
  >
    <div class="space-y-3 text-xs">
      <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
        <DotDropdownSelect
          v-if="dropdownOptions.length"
          v-model="wsPath"
          :options="dropdownOptions"
          aria-label="选择本地工作区"
          menu-width-class="w-72"
          trigger-class="rounded-xl bg-[var(--ui-surface-subtle)]"
        />
        <input
          v-else
          v-model="wsPath"
          type="text"
          placeholder="输入本地目录路径（如 D:\Projects\my-app）"
          class="h-8 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
        />
        <div class="flex items-center gap-1.5 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 focus-within:border-[var(--ui-accent)]">
          <Search :size="12.5" class="shrink-0 text-[var(--ui-text-muted)]" />
          <input
            v-model="wsQuery"
            type="text"
            placeholder="过滤文件名/路径…（Enter 刷新）"
            class="h-8 min-w-0 flex-1 bg-transparent text-xs text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
            @keydown.enter.prevent="refreshFiles"
          />
          <button
            type="button"
            class="text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]"
            @click="refreshFiles"
          >
            <RefreshCw :size="12" :class="{ 'animate-spin': loading }" />
          </button>
        </div>
      </div>

      <div class="max-h-72 space-y-1 overflow-y-auto rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-2">
        <div v-if="loading" class="py-8 text-center text-[var(--ui-text-muted)]">
          正在扫描工作区文件…
        </div>
        <div v-else-if="!wsFiles.length" class="py-8 text-center text-[var(--ui-text-muted)]">
          没有找到匹配的工作区文件。
        </div>
        <button
          v-for="entry in wsFiles"
          :key="entry.relativePath"
          type="button"
          class="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition hover:bg-[var(--ui-surface-hover)]"
          :disabled="attachingRelPath === entry.relativePath"
          @click="pickFile(entry)"
        >
          <span class="flex min-w-0 flex-1 items-center gap-2">
            <ImagePlus v-if="entry.isImage" :size="13" class="shrink-0 text-[var(--ui-accent)]" />
            <FileCode2 v-else :size="13" class="shrink-0 text-[var(--ui-text-muted)]" />
            <span class="truncate font-mono text-[11.5px] text-[var(--ui-text)]">{{ entry.relativePath }}</span>
          </span>
          <span class="shrink-0 text-[10.5px] text-[var(--ui-text-muted)]">
            {{ attachingRelPath === entry.relativePath ? "读取中…" : formatFileSize(entry.sizeBytes) }}
          </span>
        </button>
      </div>
    </div>
  </ModalDialog>
</template>
