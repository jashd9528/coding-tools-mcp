<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { FolderInput } from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import DotDropdownSelect, {
  type DotDropdownOption,
} from "$src/components/dot/DotDropdownSelect.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import {
  saveDotArtifactToWorkspace,
  type DotLibraryFileView,
  type DotRoomMessageView,
} from "$lib/api/dot-accounts";
import { listWorkspaces } from "$lib/api/workspaces";
import type { WorkspaceProfile } from "$lib/types";
import { showToast } from "$lib/stores/toast";

export type DotSaveWsSource =
  | { kind: "library"; file: DotLibraryFileView }
  | { kind: "message"; msg: DotRoomMessageView }
  | { kind: "export_md"; title: string; markdown: string };

const props = defineProps<{
  open: boolean;
  accountId: string;
  source: DotSaveWsSource | null;
}>();

const emit = defineEmits<{
  close: [];
}>();

const wsList = ref<WorkspaceProfile[]>([]);
const wsPath = ref("");
const wsRelPath = ref("");
const busy = ref(false);

const workspaceDropdownOptions = computed<DotDropdownOption[]>(() =>
  wsList.value.map((w) => ({
    value: w.path,
    label: w.name,
    subtitle: w.path,
    iconKind: "file",
  })),
);

async function submitSave() {
  const src = props.source;
  if (!src || !wsPath.value.trim() || !wsRelPath.value.trim() || busy.value) return;
  busy.value = true;
  try {
    const saved = await saveDotArtifactToWorkspace({
      workspacePath: wsPath.value.trim(),
      relativePath: wsRelPath.value.trim(),
      accountId: src.kind === "library" ? props.accountId : null,
      libraryFileId: src.kind === "library" ? src.file.id : null,
      textContent:
        src.kind === "message"
          ? src.msg.text
          : src.kind === "export_md"
            ? src.markdown
            : null,
    });
    showToast(`已保存到工作区：${saved}`, { kind: "success", duration: 5000 });
    emit("close");
  } catch (error) {
    showToast(String(error), { title: "保存到工作区失败", kind: "error" });
  } finally {
    busy.value = false;
  }
}

watch(
  () => [props.open, props.source] as const,
  async ([isOpen, src]) => {
    if (!isOpen || !src) return;
    if (src.kind === "library") {
      wsRelPath.value = src.file.name;
    } else if (src.kind === "export_md") {
      wsRelPath.value = src.title;
    } else {
      const stamp = new Date().toISOString().replace(/[:T]/g, "-").slice(0, 16);
      wsRelPath.value = `dot-notes/dot-${stamp}.md`;
    }
    try {
      const list = await listWorkspaces();
      wsList.value = list;
      if (!wsPath.value && list.length > 0) {
        wsPath.value = list[0].path;
      }
    } catch (error) {
      showToast(String(error), { title: "读取工作区列表失败", kind: "error" });
    }
  },
);
</script>

<template>
  <ModalDialog
    :open="open"
    title="保存到本地项目工作区"
    description="直接将 Dot 文件或消息内容写入已注册的本地项目目录（支持子目录自动创建）。"
    @close="emit('close')"
  >
    <div class="space-y-3 text-xs">
      <div>
        <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]">目标工作区</label>
        <DotDropdownSelect
          v-if="workspaceDropdownOptions.length"
          v-model="wsPath"
          :options="workspaceDropdownOptions"
          aria-label="选择目标工作区"
          menu-width-class="w-full"
          trigger-class="rounded-xl bg-[var(--ui-surface-subtle)]"
        />
        <input
          v-else
          v-model="wsPath"
          type="text"
          placeholder="输入本地工作区绝对路径（如 D:\Projects\my-app）"
          class="h-8 w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
        />
      </div>
      <div>
        <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]">工作区内保存路径</label>
        <input
          v-model="wsRelPath"
          type="text"
          placeholder="例如 docs/notes.md 或 output.pdf"
          class="h-8 w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
        />
      </div>
      <div class="flex justify-end gap-2">
        <BaseButton variant="secondary" size="sm" @click="emit('close')">取消</BaseButton>
        <BaseButton
          variant="primary"
          size="sm"
          :busy="busy"
          :disabled="!wsPath.trim() || !wsRelPath.trim()"
          @click="submitSave"
        >
          <FolderInput :size="12.5" />
          <span>写入工作区</span>
        </BaseButton>
      </div>
    </div>
  </ModalDialog>
</template>
