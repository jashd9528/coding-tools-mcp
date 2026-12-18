<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import type { DotRoomAttachmentView, DotRoomMessageView } from "$lib/api/dot-accounts";
import { renderDotMarkdown } from "$lib/dot/render-markdown";

const props = defineProps<{
  messages: DotRoomMessageView[];
  activeMessageId: string | null;
  dotName: string;
  imageUrls: Record<string, string>;
  matchedMessageIds?: Set<string>;
}>();

const emit = defineEmits<{
  jump: [messageId: string];
}>();

const hoveredMsg = ref<DotRoomMessageView | null>(null);
const hoveredTopPx = ref(0);
const railRef = ref<HTMLDivElement | null>(null);
const listRef = ref<HTMLDivElement | null>(null);
const tickRefs = new Map<string, HTMLButtonElement>();

function setTickRef(id: string, el: unknown) {
  if (el instanceof HTMLButtonElement) tickRefs.set(id, el);
  else tickRefs.delete(id);
}

watch(
  () => props.activeMessageId,
  async (id) => {
    if (!id) return;
    await nextTick();
    const btn = tickRefs.get(id);
    const list = listRef.value;
    if (btn && list) {
      const listRect = list.getBoundingClientRect();
      const btnRect = btn.getBoundingClientRect();
      const targetTop =
        list.scrollTop + (btnRect.top - listRect.top) - (list.clientHeight - btnRect.height) / 2;
      list.scrollTo({ top: Math.max(0, targetTop), behavior: "smooth" });
    }
  },
);

function barWidthClass(msg: DotRoomMessageView, isActive: boolean, isHovered: boolean): string {
  if (isHovered || isActive) return "w-6";
  const len = (msg.text || "").trim().length;
  if (len > 280) return "w-5";
  if (len > 110) return "w-4";
  if (len > 36) return "w-3";
  return "w-2";
}

function summaryTitle(msg: DotRoomMessageView): string {
  const clean = (msg.text || "")
    .replace(/```[\s\S]*?```/g, " [代码片段] ")
    .replace(/[#>*_`]/g, "")
    .trim();
  if (!clean) {
    if (msg.attachments.length > 0) return `[${msg.attachments.length} 个附件] ${msg.attachments[0].name}`;
    return "空消息";
  }
  const firstLine = clean.split(/\r?\n/)[0] ?? clean;
  return firstLine.length > 48 ? `${firstLine.slice(0, 48)}…` : firstLine;
}

function isImageAttachment(att: DotRoomAttachmentView): boolean {
  const mime = (att.mimeType || "").toLowerCase();
  if (mime.startsWith("image/")) return true;
  return /\.(png|jpe?g|webp|gif|bmp|avif|svg)$/i.test(att.name || "");
}

function previewImagesFor(msg: DotRoomMessageView): Array<{ key: string; src: string; name: string }> {
  const out: Array<{ key: string; src: string; name: string }> = [];
  for (const att of msg.attachments) {
    if (!isImageAttachment(att)) continue;
    const src = props.imageUrls[att.fileId];
    if (src) out.push({ key: att.fileId || att.name, src, name: att.name });
  }
  return out.slice(0, 3);
}

function previewMarkdownFor(msg: DotRoomMessageView): string {
  const raw = (msg.text || "").trim();
  if (!raw) return "";
  const clipped = raw.length > 260 ? `${raw.slice(0, 260)}…` : raw;
  return renderDotMarkdown(clipped);
}

const hoveredImages = computed(() =>
  hoveredMsg.value ? previewImagesFor(hoveredMsg.value) : [],
);

const hoveredHtml = computed(() =>
  hoveredMsg.value ? previewMarkdownFor(hoveredMsg.value) : "",
);

function formatFullTime(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString("zh-CN", {
    year: "numeric",
    month: "numeric",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

function handleBarEnter(msg: DotRoomMessageView, event: MouseEvent) {
  hoveredMsg.value = msg;
  const rail = railRef.value;
  const target = event.currentTarget as HTMLElement | null;
  if (rail && target) {
    const railRect = rail.getBoundingClientRect();
    const itemRect = target.getBoundingClientRect();
    const rawTop = itemRect.top - railRect.top - 32;
    hoveredTopPx.value = Math.max(-40, Math.min(Math.max(0, railRect.height - 160), rawTop));
  }
}

function handleRailLeave() {
  hoveredMsg.value = null;
}
</script>

<template>
  <div
    v-if="props.messages.length >= 2"
    ref="railRef"
    class="pointer-events-auto absolute left-2 top-1/2 z-20 flex -translate-y-1/2 flex-col justify-center"
    @mouseleave="handleRailLeave"
  >
    <div
      ref="listRef"
      class="dot-hide-scrollbar relative flex max-h-[240px] flex-col gap-1 overflow-y-auto rounded-xl py-2 pr-1"
    >
      <button
        v-for="msg in props.messages"
        :key="`mm-${msg.id}`"
        :ref="(el) => setTickRef(msg.id, el)"
        type="button"
        class="group flex h-2.5 shrink-0 items-center py-0.5 text-left"
        :aria-label="summaryTitle(msg)"
        @mouseenter="handleBarEnter(msg, $event)"
        @click="emit('jump', msg.id)"
      >
        <span
          class="block h-[2.5px] rounded-full transition-all duration-150"
          :class="[
            barWidthClass(msg, msg.id === props.activeMessageId, hoveredMsg?.id === msg.id),
            hoveredMsg?.id === msg.id
              ? 'bg-[var(--ui-accent)]'
              : props.matchedMessageIds?.has(msg.id)
                ? 'bg-[var(--ui-warning)]'
                : msg.id === props.activeMessageId
                  ? 'bg-[var(--ui-text)]'
                  : msg.sender === 'user'
                    ? 'bg-[var(--ui-accent)]/55 group-hover:bg-[var(--ui-accent)]'
                    : 'bg-[var(--ui-text-muted)]/50 group-hover:bg-[var(--ui-text-secondary)]',
          ]"
        />
      </button>
    </div>

    <!-- Hover Summary Preview Card (matches DSH conversation minimap) -->
    <div
      v-if="hoveredMsg"
      class="pointer-events-none absolute left-8 z-30 w-80 rounded-2xl border border-[var(--ui-line-strong)] bg-[#141824] p-3.5 text-xs shadow-2xl"
      :style="{ top: `${hoveredTopPx}px` }"
    >
      <div class="mb-1.5 flex items-center justify-between gap-2 text-[10.5px] text-[var(--ui-text-muted)]">
        <span>摘要 · {{ hoveredMsg.sender === "user" ? "我" : props.dotName }}</span>
        <span v-if="hoveredMsg.attachments.length" class="text-[var(--ui-accent)]">
          {{ hoveredMsg.attachments.length }} 附件
        </span>
      </div>

      <!-- Rendered Image Thumbnails -->
      <div v-if="hoveredImages.length" class="mb-2 flex flex-wrap gap-1.5">
        <img
          v-for="img in hoveredImages"
          :key="img.key"
          :src="img.src"
          :alt="img.name"
          class="max-h-28 max-w-full rounded-lg border border-[var(--ui-line)] bg-[#0c0e14] object-contain"
        />
      </div>

      <!-- Rendered Markdown + KaTeX Preview -->
      <div
        v-if="hoveredHtml"
        class="dot-minimap-md max-h-36 overflow-hidden break-words text-[11.5px] leading-relaxed text-[var(--ui-text)]"
        v-html="hoveredHtml"
      />
      <p
        v-else-if="hoveredMsg.attachments.length"
        class="truncate text-[11.5px] text-[var(--ui-text-secondary)]"
      >
        {{ hoveredMsg.attachments.map((a) => a.name).join(" · ") }}
      </p>

      <p class="mt-2 font-mono text-[10px] text-[var(--ui-text-muted)]">
        {{ formatFullTime(hoveredMsg.createdAt) }}
      </p>
    </div>
  </div>
</template>

<style scoped>
.dot-hide-scrollbar {
  scrollbar-width: none;
  -ms-overflow-style: none;
}
.dot-hide-scrollbar::-webkit-scrollbar {
  display: none;
}
.dot-minimap-md :deep(p) {
  margin: 0 0 0.3rem;
}
.dot-minimap-md :deep(p:last-child) {
  margin-bottom: 0;
}
.dot-minimap-md :deep(pre) {
  margin: 0.25rem 0;
  max-height: 4.5rem;
  overflow: hidden;
  border-radius: 0.45rem;
  background: rgba(0, 0, 0, 0.35);
  padding: 0.35rem 0.5rem;
  font-size: 10px;
}
.dot-minimap-md :deep(code) {
  font-size: 10.5px;
}
.dot-minimap-md :deep(.katex-display) {
  margin: 0.25rem 0;
  font-size: 0.9em;
}
</style>
