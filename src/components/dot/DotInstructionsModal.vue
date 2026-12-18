<script setup lang="ts">
import { ref, watch } from "vue";
import { Sparkles } from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import {
  getDotAccountInstructions,
  saveDotAccountInstructions,
  type DotPromptPreset,
} from "$lib/api/dot-accounts";
import { showToast } from "$lib/stores/toast";

const props = defineProps<{
  open: boolean;
  accountId: string;
  dotId: string | null;
  dotLabel: string;
  presets: DotPromptPreset[];
}>();

const emit = defineEmits<{
  close: [];
}>();

const instrText = ref("");
const instrRevision = ref(0);
const loading = ref(false);
const saving = ref(false);

async function loadCurrent() {
  loading.value = true;
  try {
    const cur = await getDotAccountInstructions(props.accountId, props.dotId);
    instrText.value = cur.instructions;
    instrRevision.value = cur.revision;
  } catch (error) {
    showToast(String(error), { title: "读取 Dot 自定义指令失败", kind: "error" });
  } finally {
    loading.value = false;
  }
}

async function saveInstructions() {
  saving.value = true;
  try {
    const saved = await saveDotAccountInstructions(props.accountId, props.dotId, instrText.value);
    instrRevision.value = saved.revision;
    showToast(`已直接写入「${props.dotLabel}」的 Dot 自定义指令 (rev ${saved.revision})`, {
      kind: "success",
    });
    emit("close");
  } catch (error) {
    showToast(String(error), { title: "写入自定义指令失败", kind: "error" });
  } finally {
    saving.value = false;
  }
}

async function applyPreset(preset: DotPromptPreset) {
  instrText.value = preset.prompt;
  await saveInstructions();
}

watch(
  () => props.open,
  (val) => {
    if (val) void loadCurrent();
  },
);
</script>

<template>
  <ModalDialog
    :open="open"
    :title="`写入 Dot 自定义指令 · ${dotLabel}`"
    description="直接通过官方 Dot /wham/user-rules (custom_instructions) 接口读取与保存当前 Dot 的自定义指令，与网页端 Dot Custom instructions 页面实时同步。"
    @close="emit('close')"
  >
    <div class="space-y-3">
      <div class="flex flex-wrap gap-1.5">
        <BaseButton
          v-for="preset in presets"
          :key="preset.id"
          variant="secondary"
          size="sm"
          :busy="saving"
          @click="applyPreset(preset)"
        >
          <Sparkles :size="12.5" />
          <span>一键写入：{{ preset.title }}</span>
        </BaseButton>
      </div>

      <p class="text-[11px] text-[var(--ui-text-muted)]">
        当前修订版：rev {{ instrRevision }} · 上限 35,000 字节（写入后在 ChatGPT Dot 网页端「Custom instructions」页面立即可见）。
      </p>

      <textarea
        v-model="instrText"
        rows="8"
        :disabled="loading"
        placeholder="Dot 自定义指令内容…"
        class="w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-3 font-mono text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
      />

      <div class="flex justify-end gap-2">
        <BaseButton variant="secondary" size="sm" @click="emit('close')">取消</BaseButton>
        <BaseButton variant="primary" size="sm" :busy="saving" @click="saveInstructions">
          保存到该 Dot
        </BaseButton>
      </div>
    </div>
  </ModalDialog>
</template>
