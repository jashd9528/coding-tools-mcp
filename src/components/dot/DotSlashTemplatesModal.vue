<script setup lang="ts">
import { ref } from "vue";
import { Plus, Trash2 } from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import {
  DEFAULT_SLASH_TEMPLATES,
  saveSlashTemplates,
  type DotSlashTemplate,
} from "$lib/dot/slash-templates";
import { showToast } from "$lib/stores/toast";

const props = defineProps<{
  open: boolean;
  templates: DotSlashTemplate[];
}>();

const emit = defineEmits<{
  close: [];
  "update:templates": [next: DotSlashTemplate[]];
}>();

const newSlashCmd = ref("");
const newSlashTitle = ref("");
const newSlashPrompt = ref("");

function addCustomSlashTemplate() {
  const cmd = newSlashCmd.value.trim().replace(/^\/+/, "");
  const title = newSlashTitle.value.trim();
  const prompt = newSlashPrompt.value.trim();
  if (!cmd || !title || !prompt) {
    showToast("请填写完整命令名、标题和模板正文", { kind: "warning" });
    return;
  }
  const next: DotSlashTemplate[] = [
    ...props.templates,
    { id: `tpl_${Date.now()}`, command: cmd, title, prompt },
  ];
  saveSlashTemplates(next);
  emit("update:templates", next);
  newSlashCmd.value = "";
  newSlashTitle.value = "";
  newSlashPrompt.value = "";
  showToast(`已添加快捷指令 /${cmd}`, { kind: "success" });
}

function removeSlashTemplate(id: string) {
  const next = props.templates.filter((t) => t.id !== id);
  saveSlashTemplates(next);
  emit("update:templates", next);
}

function resetSlashTemplates() {
  const next = DEFAULT_SLASH_TEMPLATES.map((t) => ({ ...t }));
  saveSlashTemplates(next);
  emit("update:templates", next);
  showToast("已恢复默认快捷指令模板", { kind: "info" });
}
</script>

<template>
  <ModalDialog
    :open="open"
    title="管理 / 快捷指令模板"
    description="在输入框开头输入 / 即可快速唤出以下指令模板，支持自定义增删。"
    @close="emit('close')"
  >
    <div class="max-h-[68vh] space-y-3 overflow-y-auto pr-1 text-xs">
      <div class="space-y-2 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3">
        <div class="grid grid-cols-2 gap-2">
          <input
            v-model="newSlashCmd"
            type="text"
            placeholder="命令名（如 bugfix）"
            class="h-8 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
          <input
            v-model="newSlashTitle"
            type="text"
            placeholder="简短标题（如 定位并修复 Bug）"
            class="h-8 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
        </div>
        <textarea
          v-model="newSlashPrompt"
          rows="2"
          placeholder="模板正文内容…"
          class="w-full rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface)] p-2 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
        />
        <div class="flex justify-between">
          <BaseButton variant="ghost" size="sm" @click="resetSlashTemplates">恢复默认</BaseButton>
          <BaseButton variant="primary" size="sm" @click="addCustomSlashTemplate">
            <Plus :size="12.5" />
            <span>添加模板</span>
          </BaseButton>
        </div>
      </div>

      <div class="space-y-1.5">
        <div
          v-for="tpl in templates"
          :key="tpl.id"
          class="flex items-start justify-between gap-2 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-2.5"
        >
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-1.5">
              <span class="rounded bg-[var(--ui-surface)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--ui-accent)]">
                /{{ tpl.command }}
              </span>
              <strong class="truncate text-[var(--ui-text)]">{{ tpl.title }}</strong>
            </div>
            <p class="mt-1 line-clamp-2 text-[11px] text-[var(--ui-text-muted)]">{{ tpl.prompt }}</p>
          </div>
          <button
            type="button"
            class="ui-icon-button h-7 w-7 shrink-0 text-[var(--ui-danger)]"
            title="删除模板"
            @click="removeSlashTemplate(tpl.id)"
          >
            <Trash2 :size="12.5" />
          </button>
        </div>
      </div>
    </div>
  </ModalDialog>
</template>
