<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Share2 } from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import DotDropdownSelect, {
  type DotDropdownOption,
} from "$src/components/dot/DotDropdownSelect.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import {
  dispatchDotMultiMessage,
  type DotAccountView,
  type DotRoomMessageView,
} from "$lib/api/dot-accounts";
import { showToast } from "$lib/stores/toast";

const props = defineProps<{
  open: boolean;
  sourceAccountId: string;
  sourceDotLabel: string;
  readyOtherAccounts: DotAccountView[];
  messages: DotRoomMessageView[];
}>();

const emit = defineEmits<{
  close: [];
  switched: [targetAccountId: string];
}>();

const targetId = ref("");
const messageCount = ref("10");
const extraNote = ref("");
const busy = ref(false);

const peerOptions = computed<DotDropdownOption[]>(() =>
  props.readyOtherAccounts.map((a) => ({
    value: a.id,
    label: a.name,
    subtitle: a.notes || "已导入 AT",
    iconKind: "dot",
  })),
);

async function submitHandoff() {
  if (!targetId.value || busy.value) return;
  const target = props.readyOtherAccounts.find((a) => a.id === targetId.value);
  if (!target) return;
  const count = Math.max(2, Math.min(32, Number(messageCount.value) || 10));
  const recent = props.messages.slice(-count);
  const transcript = recent
    .map((m) => {
      const who = m.sender === "user" ? "用户" : props.sourceDotLabel;
      const atts = m.attachments.length ? ` [附件: ${m.attachments.map((a) => a.name).join(", ")}]` : "";
      const body = (m.text || "").trim().slice(0, 1400);
      return `### ${who}${atts}\n${body}`;
    })
    .join("\n\n");
  const note = extraNote.value.trim();
  const handoffPrompt = [
    `以下是从另一个 Dot 账号「${props.sourceDotLabel}」交接过来的最近 ${recent.length} 条上下文记录，请接手继续推进：`,
    note ? `\n【交接要求】\n${note}` : "",
    `\n【上下文记录】\n${transcript}`,
  ]
    .filter(Boolean)
    .join("\n");

  busy.value = true;
  try {
    await dispatchDotMultiMessage({
      dispatchId: `handoff_${Date.now()}`,
      sourceAccountId: props.sourceAccountId,
      targets: [{ accountId: target.id, name: target.name, roomId: null }],
      text: handoffPrompt,
      uploads: [],
    });
    emit("close");
    showToast(`已将上下文打包转交给「${target.name}」`, { kind: "success", duration: 5000 });
    emit("switched", target.id);
  } catch (error) {
    showToast(String(error), { title: "上下文转交失败", kind: "error" });
  } finally {
    busy.value = false;
  }
}

watch(
  () => props.open,
  (val) => {
    if (!val) return;
    if (!targetId.value || !props.readyOtherAccounts.some((a) => a.id === targetId.value)) {
      targetId.value = props.readyOtherAccounts[0]?.id ?? "";
    }
    extraNote.value = "";
  },
);
</script>

<template>
  <ModalDialog
    :open="open"
    title="打包上下文转交另一个 Dot"
    description="自动提取当前房间的最近对话摘要并发送给目标 Dot 账号，发送完成后直接切换过去继续处理。"
    @close="emit('close')"
  >
    <div class="space-y-3 text-xs">
      <div class="grid grid-cols-2 gap-2.5">
        <div>
          <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]">接收接力的 Dot 账号</label>
          <DotDropdownSelect
            v-model="targetId"
            :options="peerOptions"
            aria-label="选择目标 Dot 账号"
            menu-width-class="w-60"
            trigger-class="rounded-xl bg-[var(--ui-surface-subtle)]"
          />
        </div>
        <div>
          <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]">打包最近消息条数</label>
          <input
            v-model="messageCount"
            type="number"
            min="2"
            max="32"
            class="h-8 w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
        </div>
      </div>
      <div>
        <label class="mb-1 block text-[11px] text-[var(--ui-text-secondary)]">补充交接要求（可选）</label>
        <textarea
          v-model="extraNote"
          rows="3"
          placeholder="例如：继续完成当前文档排版，或接手项目剩余重构…"
          class="w-full rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-2.5 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
        />
      </div>
      <div class="flex justify-end gap-2">
        <BaseButton variant="secondary" size="sm" @click="emit('close')">取消</BaseButton>
        <BaseButton variant="primary" size="sm" :busy="busy" @click="submitHandoff">
          <Share2 :size="12.5" />
          <span>打包转交并切换</span>
        </BaseButton>
      </div>
    </div>
  </ModalDialog>
</template>
