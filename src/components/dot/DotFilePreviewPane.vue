<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import "katex/dist/katex.min.css";
import {
  Check,
  Code2,
  Copy,
  Download,
  Eye,
  FileCode2,
  FolderInput,
  LoaderCircle,
  Maximize2,
  MessageSquarePlus,
  Minimize2,
  Printer,
  RefreshCw,
  Send,
  X,
} from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import DotDropdownSelect, {
  type DotDropdownOption,
} from "$src/components/dot/DotDropdownSelect.vue";
import DotPdfCanvasViewer, {
  type DotPdfPinPayload,
} from "$src/components/dot/DotPdfCanvasViewer.vue";
import {
  fetchDotLibraryFileBytes,
  type DotLibraryFileView,
  type DotRoomUploadInput,
} from "$lib/api/dot-accounts";
import { renderDotMarkdown } from "$lib/dot/render-markdown";
import { openUrl } from "$lib/api/app-info";
import { showToast } from "$lib/stores/toast";

export interface DotAskForChangesPayload {
  file: DotLibraryFileView;
  instruction: string;
  pageHint: string;
  selectedQuote?: string;
  cropUpload?: DotRoomUploadInput;
}

const props = defineProps<{
  accountId: string;
  file: DotLibraryFileView;
  allFiles: DotLibraryFileView[];
  downloading: boolean;
  sendingChange: boolean;
}>();

const emit = defineEmits<{
  close: [];
  selectFile: [file: DotLibraryFileView];
  download: [file: DotLibraryFileView];
  saveToWorkspace: [file: DotLibraryFileView];
  askChanges: [payload: DotAskForChangesPayload];
}>();

const loading = ref(false);
const loadError = ref("");
const blobUrl = ref<string | null>(null);
const pdfBytes = ref<Uint8Array | null>(null);
const textContent = ref<string | null>(null);
const expanded = ref(false);
const zoom = ref<string>("fit");
const renderMode = ref<"preview" | "source">("preview");
const pdfAnnotateMode = ref(false);
const textAnnotateMode = ref(false);

// Inline text-selection comment bubble for Markdown / Text / Source preview
const surfaceRef = ref<HTMLDivElement | null>(null);
const selectionPopup = ref<{
  quote: string;
  topPx: number;
  leftPx: number;
  expanded: boolean;
} | null>(null);
const selectionComment = ref("");
const selectionInputRef = ref<HTMLInputElement | null>(null);

// Ask for changes state
const askOpen = ref(false);
const askText = ref("");
const askPageHint = ref("");

// Interactive image crop annotation state
const previewImgRef = ref<HTMLImageElement | null>(null);
const selectingRect = ref(false);
const dragStart = ref<{ x: number; y: number } | null>(null);
const cropBox = ref<{ x: number; y: number; w: number; h: number } | null>(null);

const fileKind = computed<"pdf" | "html" | "svg" | "markdown" | "image" | "text" | "binary">(() => {
  const mime = props.file.mimeType.toLowerCase();
  const name = props.file.name.toLowerCase();
  if (mime === "application/pdf" || name.endsWith(".pdf") || props.file.category === "pdf") {
    return "pdf";
  }
  if (mime === "image/svg+xml" || name.endsWith(".svg")) {
    return "svg";
  }
  if (mime === "text/html" || /\.(html?|xhtml)$/i.test(name)) {
    return "html";
  }
  if (mime === "text/markdown" || /\.(md|markdown)$/i.test(name)) {
    return "markdown";
  }
  if (
    mime.startsWith("image/") ||
    props.file.category === "image" ||
    /\.(png|jpe?g|webp|gif|bmp|avif|ico)$/i.test(name)
  ) {
    return "image";
  }
  if (
    mime.startsWith("text/") ||
    mime.includes("json") ||
    mime.includes("xml") ||
    /\.(txt|json|css|js|ts|tsx|jsx|vue|py|rs|yml|yaml|toml|csv|xml|sql|sh|log)$/i.test(name)
  ) {
    return "text";
  }
  return "binary";
});

const supportsSourceToggle = computed(
  () => fileKind.value === "html" || fileKind.value === "svg" || fileKind.value === "markdown",
);

const isVisualImage = computed(
  () =>
    fileKind.value === "image" ||
    (fileKind.value === "svg" && renderMode.value === "preview"),
);

const isTextSelectable = computed(
  () =>
    textContent.value !== null &&
    (fileKind.value === "markdown" || fileKind.value === "text" || renderMode.value === "source"),
);

const imageWidthStyle = computed(() => {
  if (zoom.value === "fit") return { maxWidth: "100%" };
  return { width: `${zoom.value}%`, maxWidth: "none" };
});

function iconKindForFile(f: DotLibraryFileView): DotDropdownOption["iconKind"] {
  const mime = f.mimeType.toLowerCase();
  const name = f.name.toLowerCase();
  if (mime === "application/pdf" || name.endsWith(".pdf") || f.category === "pdf") return "pdf";
  if (mime.startsWith("image/") || f.category === "image" || /\.(png|jpe?g|webp|gif|svg)$/i.test(name)) {
    return "image";
  }
  if (mime === "text/html" || /\.html?$/i.test(name)) return "html";
  return "file";
}

function badgeForFile(f: DotLibraryFileView): string {
  const name = f.name.toLowerCase();
  if (f.category === "pdf" || name.endsWith(".pdf")) return "PDF";
  if (f.mimeType === "image/svg+xml" || name.endsWith(".svg")) return "SVG";
  if (f.category === "image" || f.mimeType.startsWith("image/")) return "图片";
  if (name.endsWith(".html") || name.endsWith(".htm")) return "HTML";
  if (name.endsWith(".md")) return "MD";
  return "文档";
}

function formatSize(bytes: number | null): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const fileDropdownOptions = computed<DotDropdownOption[]>(() =>
  props.allFiles.map((f) => ({
    value: f.id,
    label: f.name,
    badge: badgeForFile(f),
    subtitle: formatSize(f.sizeBytes),
    iconKind: iconKindForFile(f),
  })),
);

const ZOOM_OPTIONS: DotDropdownOption[] = [
  { value: "fit", label: "适应宽度", iconKind: "none" },
  { value: "40", label: "40%", iconKind: "none" },
  { value: "60", label: "60%", iconKind: "none" },
  { value: "80", label: "80%", iconKind: "none" },
  { value: "100", label: "100%", iconKind: "none" },
  { value: "125", label: "125%", iconKind: "none" },
  { value: "150", label: "150%", iconKind: "none" },
  { value: "200", label: "200%", iconKind: "none" },
];

function revokeBlob() {
  if (blobUrl.value) {
    URL.revokeObjectURL(blobUrl.value);
    blobUrl.value = null;
  }
}

let loadSeq = 0;

async function loadPreview() {
  const seq = ++loadSeq;
  revokeBlob();
  pdfBytes.value = null;
  textContent.value = null;
  cropBox.value = null;
  loadError.value = "";
  renderMode.value = "preview";
  pdfAnnotateMode.value = false;
  textAnnotateMode.value = false;
  selectionPopup.value = null;
  selectionComment.value = "";
  askOpen.value = false;
  loading.value = true;
  try {
    const raw = await fetchDotLibraryFileBytes(props.accountId, props.file.id);
    if (seq !== loadSeq) return;
    const bytes = raw instanceof ArrayBuffer ? new Uint8Array(raw) : new Uint8Array(raw as unknown as number[]);
    if (fileKind.value === "pdf") {
      pdfBytes.value = bytes;
    } else if (
      fileKind.value === "text" ||
      fileKind.value === "html" ||
      fileKind.value === "markdown"
    ) {
      textContent.value = new TextDecoder("utf-8", { fatal: false }).decode(bytes);
    } else if (fileKind.value === "svg") {
      textContent.value = new TextDecoder("utf-8", { fatal: false }).decode(bytes);
      blobUrl.value = URL.createObjectURL(new Blob([bytes], { type: "image/svg+xml" }));
    } else if (fileKind.value === "image") {
      const mime = props.file.mimeType?.startsWith("image/") ? props.file.mimeType : "image/png";
      const blob = new Blob([bytes], { type: mime });
      blobUrl.value = URL.createObjectURL(blob);
    }
  } catch (error) {
    if (seq !== loadSeq) return;
    loadError.value = String(error);
  } finally {
    if (seq === loadSeq) loading.value = false;
  }
}

function handleSelectFileId(fileId: string) {
  const next = props.allFiles.find((f) => f.id === fileId);
  if (next) emit("selectFile", next);
}

function toggleAskAction() {
  if (fileKind.value === "pdf") {
    pdfAnnotateMode.value = !pdfAnnotateMode.value;
    askOpen.value = false;
    textAnnotateMode.value = false;
    return;
  }
  if (isTextSelectable.value) {
    if (textAnnotateMode.value) {
      cancelTextAnnotate();
      return;
    }
    textAnnotateMode.value = true;
    askOpen.value = false;
    // If user already highlighted text before clicking the button, pop up the inline input right away.
    void captureCurrentSelection(true);
    return;
  }
  askOpen.value = !askOpen.value;
}

function cancelTextAnnotate() {
  textAnnotateMode.value = false;
  selectionPopup.value = null;
  selectionComment.value = "";
  window.getSelection()?.removeAllRanges();
}

async function captureCurrentSelection(autoExpand: boolean) {
  if (!isTextSelectable.value || !surfaceRef.value) return;
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed || sel.rangeCount === 0) {
    if (!autoExpand && selectionPopup.value && !selectionPopup.value.expanded) {
      selectionPopup.value = null;
    }
    return;
  }
  const quote = sel.toString().trim();
  if (!quote) return;
  const range = sel.getRangeAt(0);
  if (!surfaceRef.value.contains(range.commonAncestorContainer)) return;

  const surfaceRect = surfaceRef.value.getBoundingClientRect();
  const rangeRect = range.getBoundingClientRect();
  if (rangeRect.width <= 0 && rangeRect.height <= 0) return;

  const relTop = rangeRect.top - surfaceRect.top + surfaceRef.value.scrollTop;
  const relLeft = rangeRect.left - surfaceRect.left + rangeRect.width / 2;
  const clampedLeft = Math.max(150, Math.min(Math.max(150, surfaceRect.width - 160), relLeft));
  const shouldExpand = autoExpand || textAnnotateMode.value;

  selectionPopup.value = {
    quote: quote.slice(0, 600),
    topPx: Math.max(48, relTop - 10),
    leftPx: clampedLeft,
    expanded: shouldExpand,
  };
  if (shouldExpand) {
    selectionComment.value = "";
    await nextTick();
    selectionInputRef.value?.focus();
  }
}

async function expandSelectionPopup() {
  if (!selectionPopup.value) return;
  textAnnotateMode.value = true;
  selectionPopup.value = { ...selectionPopup.value, expanded: true };
  selectionComment.value = "";
  await nextTick();
  selectionInputRef.value?.focus();
}

function submitSelectionChange() {
  const pop = selectionPopup.value;
  const instruction = selectionComment.value.trim();
  if (!pop || !instruction || props.sendingChange) return;
  emit("askChanges", {
    file: props.file,
    instruction,
    pageHint: "",
    selectedQuote: pop.quote,
  });
  cancelTextAnnotate();
}

function openWholeFileComposerFromTextMode() {
  cancelTextAnnotate();
  askOpen.value = true;
}

function handlePreviewLinkClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  const anchor = target?.closest("a.dot-md-link") as HTMLAnchorElement | null;
  if (!anchor) return;
  const href = anchor.href;
  if (!href || !/^https?:\/\//i.test(href)) return;
  event.preventDefault();
  event.stopPropagation();
  void openUrl(href).catch((error) => {
    showToast(String(error), { title: "打开链接失败", kind: "error" });
  });
}

function handlePdfPinSubmit(payload: DotPdfPinPayload) {
  const xPos = Math.round(payload.xPct * 100);
  const yPos = Math.round(payload.yPct * 100);
  emit("askChanges", {
    file: props.file,
    instruction: payload.instruction,
    pageHint: `第 ${payload.pageNumber} 页（坐标约 ${xPos}%, ${yPos}%，见附图蓝点位置）`,
    cropUpload: payload.cropUpload,
  });
}

function onImgPointerDown(event: PointerEvent) {
  if (!askOpen.value || !isVisualImage.value || !previewImgRef.value) return;
  const rect = previewImgRef.value.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return;
  const x = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
  const y = Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height));
  selectingRect.value = true;
  dragStart.value = { x, y };
  cropBox.value = { x, y, w: 0, h: 0 };
}

function onImgPointerMove(event: PointerEvent) {
  if (!selectingRect.value || !dragStart.value || !previewImgRef.value) return;
  const rect = previewImgRef.value.getBoundingClientRect();
  const cx = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
  const cy = Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height));
  const x = Math.min(dragStart.value.x, cx);
  const y = Math.min(dragStart.value.y, cy);
  cropBox.value = {
    x,
    y,
    w: Math.abs(cx - dragStart.value.x),
    h: Math.abs(cy - dragStart.value.y),
  };
}

function onImgPointerUp() {
  if (!selectingRect.value) return;
  selectingRect.value = false;
  if (cropBox.value && (cropBox.value.w < 0.02 || cropBox.value.h < 0.02)) {
    cropBox.value = null;
  }
}

function buildCroppedImageUpload(): DotRoomUploadInput | undefined {
  const img = previewImgRef.value;
  const box = cropBox.value;
  if (!img || !box || box.w < 0.02 || box.h < 0.02 || img.naturalWidth <= 0) return undefined;
  const sx = Math.round(box.x * img.naturalWidth);
  const sy = Math.round(box.y * img.naturalHeight);
  const sw = Math.max(16, Math.round(box.w * img.naturalWidth));
  const sh = Math.max(16, Math.round(box.h * img.naturalHeight));
  const canvas = document.createElement("canvas");
  canvas.width = sw;
  canvas.height = sh;
  const ctx = canvas.getContext("2d");
  if (!ctx) return undefined;
  ctx.drawImage(img, sx, sy, sw, sh, 0, 0, sw, sh);
  const dataUrl = canvas.toDataURL("image/png");
  const commaIdx = dataUrl.indexOf(",");
  if (commaIdx < 0) return undefined;
  return {
    name: `region-${props.file.name.replace(/\.[^.]+$/, "")}.png`,
    mimeType: "image/png",
    dataBase64: dataUrl.slice(commaIdx + 1),
  };
}

function submitAskForChanges() {
  const instruction = askText.value.trim();
  if (!instruction || props.sendingChange) return;
  const cropUpload = isVisualImage.value ? buildCroppedImageUpload() : undefined;
  emit("askChanges", {
    file: props.file,
    instruction,
    pageHint: askPageHint.value.trim(),
    cropUpload,
  });
  askText.value = "";
  askPageHint.value = "";
  cropBox.value = null;
  askOpen.value = false;
}

async function copySourceText() {
  if (!textContent.value) return;
  try {
    await navigator.clipboard.writeText(textContent.value);
    showToast("已复制文件源码", { kind: "success" });
  } catch {
    showToast("无法写入剪贴板", { kind: "warning" });
  }
}

function printMarkdownToPdf() {
  if (!textContent.value) return;
  const renderedHtml = renderDotMarkdown(textContent.value);
  const safeTitle = props.file.name.replace(/[<>&"]/g, "");
  const docHtml = [
    "<!doctype html><html><head><meta charset='utf-8'>",
    `<title>${safeTitle}</title>`,
    "<style>",
    "@page { margin: 16mm; }",
    "body { font-family: 'Microsoft YaHei', 'PingFang SC', system-ui, sans-serif; color: #111827; line-height: 1.7; font-size: 13.5px; max-width: 780px; margin: 0 auto; }",
    "h1 { font-size: 22px; margin: 0 0 12px; } h2 { font-size: 17px; margin: 20px 0 8px; padding-bottom: 4px; border-bottom: 1px solid #e5e7eb; } h3 { font-size: 15px; margin: 16px 0 6px; }",
    "p { margin: 8px 0; } ul, ol { margin: 8px 0; padding-left: 22px; } li { margin: 4px 0; }",
    "blockquote { margin: 10px 0; padding: 8px 14px; border-left: 3px solid #6366f1; background: #f8fafc; }",
    "code { font-family: Consolas, monospace; background: #f3f4f6; padding: 1px 5px; border-radius: 4px; font-size: 12px; }",
    "pre { background: #f8fafc; border: 1px solid #e5e7eb; padding: 10px; border-radius: 6px; overflow-x: auto; } pre code { background: transparent; padding: 0; }",
    "table { border-collapse: collapse; width: 100%; margin: 10px 0; } th, td { border: 1px solid #d1d5db; padding: 6px 8px; text-align: left; } th { background: #f3f4f6; }",
    "hr { border: 0; border-top: 1px solid #d1d5db; margin: 14px 0; } a { color: #2563eb; }",
    "</style></head><body>",
    renderedHtml,
    "</body></html>",
  ].join("");
  const iframe = document.createElement("iframe");
  iframe.style.position = "fixed";
  iframe.style.right = "0";
  iframe.style.bottom = "0";
  iframe.style.width = "0";
  iframe.style.height = "0";
  iframe.style.border = "0";
  document.body.appendChild(iframe);
  const win = iframe.contentWindow;
  if (!win) {
    iframe.remove();
    return;
  }
  win.document.open();
  win.document.write(docHtml);
  win.document.close();
  window.setTimeout(() => {
    try {
      win.focus();
      win.print();
    } finally {
      window.setTimeout(() => iframe.remove(), 1500);
    }
  }, 250);
}

function handleAskKeydown(event: KeyboardEvent) {
  if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    submitAskForChanges();
  }
}

watch(
  () => [props.accountId, props.file.id],
  () => {
    void loadPreview();
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  revokeBlob();
});
</script>

<template>
  <section
    class="flex min-h-0 flex-col border-l border-[var(--ui-line)] bg-[var(--ui-bg)]"
    :class="
      expanded
        ? 'fixed inset-4 z-50 overflow-hidden rounded-2xl border border-[var(--ui-line-strong)] bg-[#0f1219] shadow-2xl'
        : 'min-w-[420px] flex-[1.15]'
    "
  >
    <!-- Top File Bar (File Switcher / Download / Expand / Close) -->
    <header
      class="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--ui-line)] px-3 py-1.5"
      :class="expanded ? 'bg-[#141824]' : 'bg-[var(--ui-surface)]'"
    >
      <div class="flex min-w-0 flex-1 items-center gap-2">
        <DotDropdownSelect
          class="min-w-0 flex-1"
          :model-value="file.id"
          :options="fileDropdownOptions"
          aria-label="切换预览文件"
          searchable
          search-placeholder="搜索文件名…"
          menu-width-class="w-80"
          trigger-class="bg-[var(--ui-surface-subtle)]"
          @update:model-value="handleSelectFileId"
        />
      </div>

      <div class="flex shrink-0 items-center gap-1">
        <button
          type="button"
          class="ui-icon-button h-7 w-7"
          title="重新加载预览"
          :disabled="loading"
          @click="loadPreview"
        >
          <RefreshCw :size="13" :class="{ 'animate-spin': loading }" />
        </button>
        <button
          type="button"
          class="ui-icon-button h-7 w-7"
          title="下载到本地「下载」文件夹"
          :disabled="downloading"
          @click="emit('download', file)"
        >
          <LoaderCircle v-if="downloading" :size="13" class="animate-spin text-[var(--ui-accent)]" />
          <Download v-else :size="13.5" />
        </button>
        <button
          type="button"
          class="ui-icon-button h-7 w-7"
          title="直接保存到本地项目工作区"
          @click="emit('saveToWorkspace', file)"
        >
          <FolderInput :size="13.5" />
        </button>
        <button
          type="button"
          class="ui-icon-button h-7 w-7"
          :title="expanded ? '恢复分屏' : '放大全屏预览'"
          @click="expanded = !expanded"
        >
          <Minimize2 v-if="expanded" :size="13.5" />
          <Maximize2 v-else :size="13.5" />
        </button>
        <button
          type="button"
          class="ui-icon-button h-7 w-7"
          title="关闭文件预览"
          @click="emit('close')"
        >
          <X :size="14" />
        </button>
      </div>
    </header>

    <!-- Sub-toolbar: Ask for changes + Zoom -->
    <div class="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-3 py-1.5 text-xs">
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 text-xs font-medium transition"
          :class="
            (fileKind === 'pdf' ? pdfAnnotateMode : isTextSelectable ? textAnnotateMode || askOpen : askOpen)
              ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] text-[var(--ui-accent)]'
              : 'border-[var(--ui-line)] bg-[var(--ui-surface)] text-[var(--ui-text)] hover:border-[var(--ui-line-strong)]'
          "
          @click="toggleAskAction"
        >
          <MessageSquarePlus :size="13" />
          <span>提出修改意见</span>
        </button>

        <div
          v-if="supportsSourceToggle"
          class="inline-flex rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] p-0.5 text-[11px]"
        >
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 font-medium transition"
            :class="renderMode === 'preview' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
            @click="renderMode = 'preview'"
          >
            <Eye :size="11.5" />
            <span>渲染预览</span>
          </button>
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 font-medium transition"
            :class="renderMode === 'source' ? 'bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]' : 'text-[var(--ui-text-muted)] hover:text-[var(--ui-text)]'"
            @click="renderMode = 'source'"
          >
            <Code2 :size="11.5" />
            <span>源码</span>
          </button>
        </div>

        <button
          v-if="textContent !== null && (fileKind === 'text' || renderMode === 'source')"
          type="button"
          class="inline-flex h-7 items-center gap-1 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 text-[11px] text-[var(--ui-text-secondary)] hover:text-[var(--ui-text)]"
          @click="copySourceText"
        >
          <Copy :size="11.5" />
          <span>复制源码</span>
        </button>

        <button
          v-if="fileKind === 'markdown' && renderMode === 'preview' && textContent !== null"
          type="button"
          class="inline-flex h-7 items-center gap-1 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 text-[11px] text-[var(--ui-text-secondary)] hover:border-[var(--ui-accent)] hover:text-[var(--ui-text)]"
          title="使用白底高清排版打印或另存为本地 PDF（不消耗 Dot 额度）"
          @click="printMarkdownToPdf"
        >
          <Printer :size="11.5" />
          <span>导出 PDF</span>
        </button>

        <DotDropdownSelect
          v-if="fileKind === 'pdf' || isVisualImage"
          v-model="zoom"
          :options="ZOOM_OPTIONS"
          aria-label="缩放比例"
          menu-width-class="w-32"
          trigger-class="h-7 text-[var(--ui-text-secondary)]"
        />
      </div>

      <span class="truncate text-[11px] text-[var(--ui-text-muted)]">
        {{
          askOpen && isVisualImage
            ? "可在下方图片上拖拽框选要修改的区域"
            : fileKind === "pdf"
              ? pdfAnnotateMode
                ? "点击页面任意位置打点并输入修改意见"
                : "悬停左侧横线展开缩略图 · 支持定点批注"
              : isTextSelectable && textAnnotateMode
                ? "在正文划选任意段落即可就地弹出修改意见框"
              : fileKind === "html" && renderMode === "preview"
                ? "交互式 HTML / SVG 实时渲染（沙箱隔离运行）"
                : fileKind === "svg" && renderMode === "preview"
                  ? "SVG 矢量图预览"
                  : fileKind === "markdown" && renderMode === "preview"
                    ? "Markdown / 公式渲染预览 · 支持直接划词提修改"
              : file.mimeType
        }}
      </span>
    </div>

    <!-- Inline Ask for changes Composer -->
    <div
      v-if="askOpen"
      class="shrink-0 space-y-2 border-b border-[var(--ui-accent)]/35 bg-[var(--ui-surface)] p-3 text-xs"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="font-medium text-[var(--ui-text)]">
          针对「{{ file.name }}」向 Dot 提修改意见
        </span>
        <div class="flex items-center gap-2">
          <input
            v-if="fileKind !== 'image'"
            v-model="askPageHint"
            type="text"
            placeholder="页码/位置（可选，如 第2页 第37题）"
            class="h-7 w-52 rounded-lg border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2 text-[11px] text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          />
          <span
            v-else-if="cropBox"
            class="inline-flex items-center gap-1 rounded-full bg-[var(--ui-accent-soft)] px-2 py-0.5 text-[10.5px] text-[var(--ui-accent)]"
          >
            已框选局部区域
            <button type="button" class="hover:text-[var(--ui-danger)]" @click="cropBox = null">
              <X :size="10.5" />
            </button>
          </span>
        </div>
      </div>
      <div class="flex items-end gap-2">
        <textarea
          v-model="askText"
          rows="2"
          placeholder="描述你想如何修改这份文件…（Enter 直接发给 Dot，Shift+Enter 换行）"
          class="min-w-0 flex-1 resize-none rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] px-2.5 py-1.5 text-xs text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
          @keydown="handleAskKeydown"
        />
        <BaseButton
          variant="primary"
          size="sm"
          :busy="sendingChange"
          :disabled="!askText.trim()"
          @click="submitAskForChanges"
        >
          <Send :size="12.5" />
          <span>发给 Dot 修改</span>
        </BaseButton>
      </div>
    </div>

    <!-- Main File Preview Surface -->
    <div
      ref="surfaceRef"
      class="relative min-h-0 flex-1 overflow-auto bg-[var(--ui-surface-subtle)]"
      @mouseup="captureCurrentSelection(false)"
    >
      <div
        v-if="loading"
        class="flex h-full flex-col items-center justify-center gap-2 text-xs text-[var(--ui-text-muted)]"
      >
        <LoaderCircle :size="20" class="animate-spin text-[var(--ui-accent)]" />
        <span>正在加载「{{ file.name }}」…</span>
      </div>

      <div
        v-else-if="loadError"
        class="mx-auto mt-10 max-w-md rounded-2xl border border-[var(--ui-danger)]/40 bg-[var(--ui-danger-soft)] p-4 text-center text-xs text-[var(--ui-danger)]"
      >
        <p>{{ loadError }}</p>
        <div class="mt-3 flex justify-center gap-2">
          <BaseButton variant="secondary" size="sm" @click="loadPreview">重试加载</BaseButton>
          <BaseButton variant="primary" size="sm" @click="emit('download', file)">直接下载</BaseButton>
        </div>
      </div>

      <!-- Native PDF Viewer -->
      <DotPdfCanvasViewer
        v-else-if="fileKind === 'pdf' && pdfBytes"
        :pdf-bytes="pdfBytes"
        :file-name="file.name"
        :zoom="zoom"
        :annotate-mode="pdfAnnotateMode"
        :sending-change="sendingChange"
        @update:annotate-mode="pdfAnnotateMode = $event"
        @submit-pin-change="handlePdfPinSubmit"
      />

      <!-- Live Interactive HTML / SVG Animation Sandbox Viewer -->
      <iframe
        v-else-if="fileKind === 'html' && renderMode === 'preview' && textContent !== null"
        :key="`html:${file.id}`"
        :srcdoc="textContent"
        :title="file.name"
        sandbox="allow-scripts allow-forms allow-pointer-lock allow-popups"
        class="block h-full w-full border-0 bg-[#0d111a]"
      />

      <!-- Rendered Markdown + KaTeX Preview -->
      <div
        v-else-if="fileKind === 'markdown' && renderMode === 'preview' && textContent !== null"
        class="min-h-full bg-[var(--ui-bg)] px-7 pb-16 pt-6"
        @click="handlePreviewLinkClick"
      >
        <article
          class="dot-md-doc mx-auto w-full max-w-[1100px] break-words text-[14px] leading-7 text-[var(--ui-text)]"
          v-html="renderDotMarkdown(textContent)"
        />
      </div>

      <!-- Image / SVG Viewer with Optional Drag-to-Box Annotation -->
      <div
        v-else-if="isVisualImage && blobUrl"
        class="flex min-h-full items-center justify-center p-4"
      >
        <div
          class="relative inline-block select-none"
          :class="askOpen ? 'cursor-crosshair' : ''"
          @pointerdown="onImgPointerDown"
          @pointermove="onImgPointerMove"
          @pointerup="onImgPointerUp"
        >
          <img
            ref="previewImgRef"
            :src="blobUrl"
            :alt="file.name"
            draggable="false"
            :style="imageWidthStyle"
            class="block rounded-xl border border-[var(--ui-line)] shadow-lg"
          />
          <div
            v-if="cropBox && cropBox.w > 0.01 && cropBox.h > 0.01"
            class="pointer-events-none absolute rounded border-2 border-[var(--ui-accent)] bg-[var(--ui-accent)]/15"
            :style="{
              left: `${cropBox.x * 100}%`,
              top: `${cropBox.y * 100}%`,
              width: `${cropBox.w * 100}%`,
              height: `${cropBox.h * 100}%`,
            }"
          />
        </div>
      </div>

      <!-- Source / Plain Text / Code Viewer -->
      <pre
        v-else-if="textContent !== null && (fileKind === 'text' || renderMode === 'source')"
        class="min-h-full whitespace-pre-wrap break-words p-4 pb-16 font-mono text-xs leading-relaxed text-[var(--ui-text)]"
      >{{ textContent }}</pre>

      <!-- Binary Fallback -->
      <div
        v-else
        class="flex h-full flex-col items-center justify-center gap-3 p-6 text-center text-xs text-[var(--ui-text-muted)]"
      >
        <FileCode2 :size="28" class="text-[var(--ui-accent)]" />
        <p class="font-medium text-[var(--ui-text)]">{{ file.name }}</p>
        <p>该文件类型（{{ file.mimeType }}）暂不支持直接内嵌预览，可下载到本地打开。</p>
        <BaseButton variant="primary" size="sm" @click="emit('download', file)">
          <Download :size="13" />
          <span>下载到本地</span>
        </BaseButton>
      </div>

      <!-- Inline Floating Comment Bubble Anchored to Highlighted Text -->
      <div
        v-if="selectionPopup && isTextSelectable"
        class="absolute z-30"
        :style="{
          top: `${selectionPopup.topPx}px`,
          left: `${selectionPopup.leftPx}px`,
          transform: 'translate(-50%, -100%)',
        }"
        @mouseup.stop
        @mousedown.stop
      >
        <button
          v-if="!selectionPopup.expanded"
          type="button"
          class="inline-flex items-center gap-1.5 rounded-full border border-[var(--ui-accent)] bg-[#141824] px-3 py-1.5 text-xs font-medium text-[var(--ui-text)] shadow-2xl transition hover:bg-[#1e2438]"
          @click="expandSelectionPopup"
        >
          <MessageSquarePlus :size="13" class="text-[var(--ui-accent)]" />
          <span>针对选中内容提修改</span>
        </button>

        <div
          v-else
          class="w-80 rounded-2xl border border-[var(--ui-line-strong)] bg-[#141824] p-2.5 text-xs shadow-2xl"
        >
          <div class="mb-1.5 flex items-center justify-between gap-2 text-[10.5px] text-[var(--ui-text-muted)]">
            <span class="truncate">已选：「{{ selectionPopup.quote }}」</span>
            <button
              type="button"
              class="shrink-0 hover:text-[var(--ui-text)]"
              title="关闭"
              @click="selectionPopup = null"
            >
              <X :size="12" />
            </button>
          </div>
          <div class="flex items-center gap-1.5 rounded-full border border-[var(--ui-line)] bg-[#0c0f17] p-1 pl-3 focus-within:border-[var(--ui-accent)]">
            <input
              ref="selectionInputRef"
              v-model="selectionComment"
              type="text"
              placeholder="描述要修改的内容或提问…"
              class="min-w-0 flex-1 bg-transparent text-xs text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
              @keydown.enter.prevent="submitSelectionChange"
              @keydown.escape.prevent="selectionPopup = null"
            />
            <button
              type="button"
              class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)] transition hover:opacity-90 disabled:opacity-40"
              :disabled="!selectionComment.trim() || sendingChange"
              title="发给 Dot 修改"
              @click="submitSelectionChange"
            >
              <LoaderCircle v-if="sendingChange" :size="13" class="animate-spin" />
              <Check v-else :size="14" />
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Bottom Floating Pill for Markdown/Text Selection Annotate Mode -->
    <div
      v-if="textAnnotateMode && isTextSelectable"
      class="pointer-events-none sticky bottom-4 z-30 -mt-12 flex justify-center pb-3"
    >
      <div class="pointer-events-auto flex items-center gap-2.5 rounded-full border border-[var(--ui-line-strong)] bg-[#141824]/95 px-4 py-2 text-xs text-[var(--ui-text)] shadow-2xl backdrop-blur-md">
        <span class="font-medium">划选正文内容提出修改意见</span>
        <button
          type="button"
          class="rounded-full border border-[var(--ui-line)] bg-[#1d2334] px-2.5 py-0.5 text-[11px] text-[var(--ui-text-secondary)] transition hover:text-[var(--ui-text)]"
          @click="openWholeFileComposerFromTextMode"
        >
          整篇修改
        </button>
        <button
          type="button"
          class="rounded-full bg-[#242a3d] px-2.5 py-0.5 text-[11px] text-[var(--ui-text-secondary)] transition hover:bg-[#2f3750] hover:text-[var(--ui-text)]"
          @click="cancelTextAnnotate"
        >
          取消
        </button>
      </div>
    </div>
  </section>
</template>

<style scoped>
.dot-md-doc :deep(.dot-md-h1) {
  margin: 0.25rem 0 0.85rem;
  font-size: 1.45rem;
  font-weight: 700;
  line-height: 1.35;
  letter-spacing: -0.01em;
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-h2) {
  margin: 1.5rem 0 0.7rem;
  padding-bottom: 0.35rem;
  border-bottom: 1px solid var(--ui-line);
  font-size: 1.18rem;
  font-weight: 700;
  line-height: 1.4;
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-h3) {
  margin: 1.2rem 0 0.5rem;
  font-size: 1.02rem;
  font-weight: 700;
  line-height: 1.45;
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-h4) {
  margin: 0.95rem 0 0.4rem;
  font-size: 0.94rem;
  font-weight: 600;
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-p) {
  margin: 0.55rem 0;
  color: var(--ui-text-secondary);
}
.dot-md-doc :deep(strong) {
  font-weight: 700;
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-ul) {
  margin: 0.55rem 0;
  padding-left: 1.45rem;
  list-style: disc;
  color: var(--ui-text-secondary);
}
.dot-md-doc :deep(.dot-md-ol) {
  margin: 0.55rem 0;
  padding-left: 1.55rem;
  list-style: decimal;
  color: var(--ui-text-secondary);
}
.dot-md-doc :deep(.dot-md-ul li),
.dot-md-doc :deep(.dot-md-ol li) {
  margin: 0.3rem 0;
}
.dot-md-doc :deep(.dot-md-ul li::marker),
.dot-md-doc :deep(.dot-md-ol li::marker) {
  color: var(--ui-accent);
}
.dot-md-doc :deep(.dot-md-quote) {
  margin: 0.85rem 0;
  padding: 0.65rem 1rem;
  border-left: 3px solid var(--ui-accent);
  border-radius: 0 0.75rem 0.75rem 0;
  background: color-mix(in srgb, var(--ui-surface) 85%, transparent);
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-hr) {
  margin: 1.25rem 0;
  border: 0;
  border-top: 1px solid var(--ui-line-strong);
}
.dot-md-doc :deep(.dot-md-inline-code) {
  display: inline-block;
  padding: 0.05rem 0.42rem;
  margin: 0 0.1rem;
  border: 1px solid var(--ui-line);
  border-radius: 0.42rem;
  background: var(--ui-surface);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.86em;
  line-height: 1.45;
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-code-block) {
  margin: 0.85rem 0;
  overflow: hidden;
  border: 1px solid var(--ui-line);
  border-radius: 0.85rem;
  background: #0d1018;
}
.dot-md-doc :deep(.dot-md-code-lang) {
  border-bottom: 1px solid var(--ui-line);
  padding: 0.3rem 0.75rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.72rem;
  color: var(--ui-text-muted);
}
.dot-md-doc :deep(.dot-md-code-block pre) {
  margin: 0;
  overflow-x: auto;
  padding: 0.8rem 0.9rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.82rem;
  line-height: 1.55;
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-link) {
  color: #60a5fa;
  text-decoration: underline;
  text-underline-offset: 3px;
}
.dot-md-doc :deep(.dot-md-link:hover) {
  color: #93c5fd;
}
.dot-md-doc :deep(.dot-md-table-wrap) {
  margin: 0.9rem 0;
  overflow-x: auto;
  border: 1px solid var(--ui-line);
  border-radius: 0.75rem;
}
.dot-md-doc :deep(.dot-md-table) {
  width: 100%;
  border-collapse: collapse;
  font-size: 0.85rem;
}
.dot-md-doc :deep(.dot-md-table th),
.dot-md-doc :deep(.dot-md-table td) {
  border-bottom: 1px solid var(--ui-line);
  padding: 0.5rem 0.75rem;
  text-align: left;
}
.dot-md-doc :deep(.dot-md-table th) {
  background: var(--ui-surface);
  font-weight: 600;
  color: var(--ui-text);
}
.dot-md-doc :deep(.dot-md-math-block) {
  margin: 0.85rem 0;
  overflow-x: auto;
  padding: 0.35rem 0;
}
</style>
