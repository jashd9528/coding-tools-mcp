<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  Code2,
  Eye,
  FileCode2,
  GitCompareArrows,
  LoaderCircle,
  Paperclip,
  RefreshCw,
  X,
} from "@lucide/vue";
import {
  readDotWorkspaceChangeDetail,
  type DotWorkspaceChangeDetail,
} from "$lib/api/dot-accounts";
import { renderDotMarkdown } from "$lib/dot/render-markdown";

const props = defineProps<{
  workspacePath: string;
  relativePath: string;
}>();

const emit = defineEmits<{
  close: [];
  attachFile: [workspacePath: string, relativePath: string];
}>();

const loading = ref(false);
const errorMsg = ref("");
const detail = ref<DotWorkspaceChangeDetail | null>(null);
const viewTab = ref<"diff" | "preview" | "source">("preview");

const lowerName = computed(() => props.relativePath.toLowerCase());
const isHtml = computed(() => lowerName.value.endsWith(".html") || lowerName.value.endsWith(".htm"));
const isMarkdown = computed(
  () => lowerName.value.endsWith(".md") || lowerName.value.endsWith(".markdown"),
);
const canRichPreview = computed(() => isHtml.value || isMarkdown.value);

const renderedMarkdownHtml = computed(() =>
  isMarkdown.value && detail.value?.contentText
    ? renderDotMarkdown(detail.value.contentText)
    : "",
);

const diffLines = computed(() => {
  const raw = detail.value?.diffText;
  if (!raw) return [];
  return raw.split(/\r?\n/).map((line, idx) => {
    let kind: "add" | "del" | "hunk" | "meta" | "ctx" = "ctx";
    if (line.startsWith("+++") || line.startsWith("---") || line.startsWith("diff ") || line.startsWith("index ")) {
      kind = "meta";
    } else if (line.startsWith("@@")) {
      kind = "hunk";
    } else if (line.startsWith("+")) {
      kind = "add";
    } else if (line.startsWith("-")) {
      kind = "del";
    }
    return { idx, line, kind };
  });
});

async function loadDetail() {
  if (!props.workspacePath || !props.relativePath) return;
  loading.value = true;
  errorMsg.value = "";
  try {
    const res = await readDotWorkspaceChangeDetail(props.workspacePath, props.relativePath);
    detail.value = res;
    if (res.diffText && !isHtml.value) {
      viewTab.value = "diff";
    } else if (canRichPreview.value) {
      viewTab.value = "preview";
    } else {
      viewTab.value = "source";
    }
  } catch (err) {
    errorMsg.value = String(err);
  } finally {
    loading.value = false;
  }
}

watch(
  () => [props.workspacePath, props.relativePath] as const,
  () => {
    void loadDetail();
  },
  { immediate: true },
);
</script>

<template>
  <section class="flex min-h-0 w-[46%] min-w-[380px] shrink-0 flex-col border-l border-[var(--ui-line)] bg-[var(--ui-surface)]">
    <!-- Header -->
    <div class="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-2">
      <div class="flex min-w-0 items-center gap-2">
        <FileCode2 :size="14" class="shrink-0 text-[var(--ui-accent)]" />
        <span class="truncate font-mono text-xs font-medium text-[var(--ui-text)]" :title="relativePath">
          {{ relativePath }}
        </span>
      </div>
      <div class="flex shrink-0 items-center gap-1">
        <button
          type="button"
          class="inline-flex h-6.5 items-center gap-1 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2 text-[11px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-line-strong)] hover:text-[var(--ui-text)]"
          title="将此本地文件附带到 Dot 输入框"
          @click="emit('attachFile', workspacePath, relativePath)"
        >
          <Paperclip :size="11.5" />
          <span>附给 Dot</span>
        </button>
        <button
          type="button"
          class="ui-icon-button h-6.5 w-6.5"
          title="重新读取本地文件与 Diff"
          @click="loadDetail"
        >
          <RefreshCw :size="12.5" :class="{ 'animate-spin': loading }" />
        </button>
        <button
          type="button"
          class="ui-icon-button h-6.5 w-6.5"
          title="关闭本地预览"
          @click="emit('close')"
        >
          <X :size="13.5" />
        </button>
      </div>
    </div>

    <!-- Sub-toolbar: Diff / Live Preview / Source tabs -->
    <div class="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--ui-line)] bg-[#121622] px-3 py-1.5 text-[11px]">
      <div class="inline-flex rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-0.5">
        <button
          v-if="detail?.diffText"
          type="button"
          class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 transition"
          :class="
            viewTab === 'diff'
              ? 'bg-[var(--ui-accent-soft)] font-medium text-[var(--ui-accent)]'
              : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'
          "
          @click="viewTab = 'diff'"
        >
          <GitCompareArrows :size="11.5" />
          <span>Git Diff</span>
        </button>
        <button
          v-if="canRichPreview"
          type="button"
          class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 transition"
          :class="
            viewTab === 'preview'
              ? 'bg-[var(--ui-accent-soft)] font-medium text-[var(--ui-accent)]'
              : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'
          "
          @click="viewTab = 'preview'"
        >
          <Eye :size="11.5" />
          <span>{{ isHtml ? "网页预览" : "渲染预览" }}</span>
        </button>
        <button
          type="button"
          class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 transition"
          :class="
            viewTab === 'source'
              ? 'bg-[var(--ui-accent-soft)] font-medium text-[var(--ui-accent)]'
              : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'
          "
          @click="viewTab = 'source'"
        >
          <Code2 :size="11.5" />
          <span>源码</span>
        </button>
      </div>
      <span class="truncate font-mono text-[10.5px] text-[var(--ui-text-muted)]">
        {{ workspacePath }}
      </span>
    </div>

    <!-- Body -->
    <div class="relative flex min-h-0 flex-1 flex-col overflow-hidden bg-[#0e111a]">
      <div
        v-if="loading && !detail"
        class="flex flex-1 items-center justify-center gap-2 text-xs text-[var(--ui-text-muted)]"
      >
        <LoaderCircle :size="16" class="animate-spin text-[var(--ui-accent)]" />
        <span>正在读取工作区文件…</span>
      </div>

      <div
        v-else-if="errorMsg"
        class="m-4 rounded-xl border border-[var(--ui-danger)]/40 bg-[var(--ui-danger-soft)] p-3 text-xs text-[var(--ui-danger)]"
      >
        {{ errorMsg }}
      </div>

      <!-- Git Diff View -->
      <div v-else-if="viewTab === 'diff' && detail?.diffText" class="min-h-0 flex-1 overflow-auto p-3 font-mono text-[11.5px] leading-5">
        <div
          v-for="row in diffLines"
          :key="row.idx"
          class="whitespace-pre-wrap break-all px-2 py-0.5"
          :class="
            row.kind === 'add'
              ? 'bg-emerald-500/15 text-emerald-300'
              : row.kind === 'del'
                ? 'bg-rose-500/15 text-rose-300'
                : row.kind === 'hunk'
                  ? 'bg-sky-500/15 font-semibold text-sky-300'
                  : row.kind === 'meta'
                    ? 'text-[var(--ui-text-muted)]'
                    : 'text-[var(--ui-text-secondary)]'
          "
        >
          {{ row.line }}
        </div>
      </div>

      <!-- Live HTML Sandboxed Preview -->
      <iframe
        v-else-if="viewTab === 'preview' && isHtml && detail?.contentText"
        :srcdoc="detail.contentText"
        sandbox="allow-scripts allow-forms allow-modals"
        class="h-full w-full border-0 bg-white"
        :title="relativePath"
      />

      <!-- Styled Markdown Preview -->
      <div
        v-else-if="viewTab === 'preview' && isMarkdown && detail?.contentText"
        class="min-h-0 flex-1 overflow-auto p-5"
      >
        <article
          class="dot-ws-md mx-auto max-w-3xl text-xs leading-relaxed text-[var(--ui-text)]"
          v-html="renderedMarkdownHtml"
        />
      </div>

      <!-- Source View -->
      <pre
        v-else
        class="min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-words p-4 font-mono text-[11.5px] leading-relaxed text-[var(--ui-text-secondary)]"
      >{{ detail?.contentText ?? "（文件过大或为二进制格式，无法以文本预览）" }}</pre>
    </div>
  </section>
</template>

<style scoped>
.dot-ws-md :deep(h1),
.dot-ws-md :deep(h2),
.dot-ws-md :deep(h3) {
  font-weight: 700;
  margin: 0.9rem 0 0.4rem;
  color: var(--ui-text);
}
.dot-ws-md :deep(h1) { font-size: 1.25rem; border-bottom: 1px solid var(--ui-line); padding-bottom: 0.3rem; }
.dot-ws-md :deep(h2) { font-size: 1.08rem; }
.dot-ws-md :deep(p) { margin: 0.45rem 0; }
.dot-ws-md :deep(ul),
.dot-ws-md :deep(ol) { margin: 0.45rem 0; padding-left: 1.4rem; }
.dot-ws-md :deep(ul) { list-style: disc; }
.dot-ws-md :deep(ol) { list-style: decimal; }
.dot-ws-md :deep(code) { font-family: ui-monospace, monospace; background: rgba(255, 255, 255, 0.08); padding: 0.1rem 0.3rem; border-radius: 0.3rem; }
.dot-ws-md :deep(pre) { background: #141824; border: 1px solid var(--ui-line); padding: 0.75rem; border-radius: 0.65rem; overflow-x: auto; margin: 0.6rem 0; }
</style>
