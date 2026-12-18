<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  ArrowDown,
  ArrowUp,
  Check,
  LoaderCircle,
  PanelLeftClose,
  PanelLeftOpen,
  Search,
  X,
} from "@lucide/vue";
import {
  GlobalWorkerOptions,
  getDocument,
  type PDFDocumentLoadingTask,
  type PDFDocumentProxy,
  type RenderTask,
} from "pdfjs-dist";
import pdfWorkerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import type { DotRoomUploadInput } from "$lib/api/dot-accounts";

GlobalWorkerOptions.workerSrc = pdfWorkerUrl;

export interface DotPdfPinPayload {
  pageNumber: number;
  xPct: number;
  yPct: number;
  instruction: string;
  cropUpload?: DotRoomUploadInput;
}

interface ActivePin {
  pageNumber: number;
  xPct: number;
  yPct: number;
}

const props = defineProps<{
  pdfBytes: Uint8Array;
  fileName: string;
  zoom: string;
  annotateMode: boolean;
  sendingChange: boolean;
}>();

const emit = defineEmits<{
  "update:annotateMode": [value: boolean];
  submitPinChange: [payload: DotPdfPinPayload];
}>();

const scrollContainerRef = ref<HTMLDivElement | null>(null);
const minimapListRef = ref<HTMLDivElement | null>(null);
const thumbListRef = ref<HTMLDivElement | null>(null);
const pageCount = ref(0);
const currentPage = ref(1);
const rendering = ref(false);
const renderError = ref("");
const thumbRailOpen = ref(false);
const thumbRailPinned = ref(false);
const activePin = ref<ActivePin | null>(null);
const pinComment = ref("");
const pinInputRef = ref<HTMLInputElement | null>(null);
const pagePlaceholderSize = ref<{ width: number; height: number }>({ width: 580, height: 760 });
const thumbPlaceholderHeight = ref(168);

// Feature 1: Direct page jump + per-file progress memory + full-text PDF search
const PDF_PROGRESS_KEY = "dot_pdf_last_page_v1";
const pageJumpInput = ref("1");
const resumedFromPage = ref<number | null>(null);
const pdfSearchOpen = ref(false);
const pdfSearchQuery = ref("");
const pdfSearchBusy = ref(false);
const pdfSearchMatches = ref<Array<{ page: number; snippet: string }>>([]);
const pdfSearchIdx = ref(0);
const pdfSearchInputRef = ref<HTMLInputElement | null>(null);
const pageTextCache = new Map<number, string>();
let pdfSearchToken = 0;

const pageCanvases = new Map<number, HTMLCanvasElement>();
const pageWrappers = new Map<number, HTMLDivElement>();
const thumbCanvases = new Map<number, HTMLCanvasElement>();
const thumbButtons = new Map<number, HTMLButtonElement>();
const minimapTicks = new Map<number, HTMLSpanElement>();
const activePageTasks = new Map<number, RenderTask>();
const renderedPageZoomKey = new Map<number, string>();
const renderingThumbPages = new Set<number>();
let thumbRenderToken = 0;

let pdfDoc: PDFDocumentProxy | null = null;
let pdfTask: PDFDocumentLoadingTask | null = null;
let docLoadSeq = 0;
let renderSeq = 0;
let resizeObserver: ResizeObserver | null = null;
let resizeTimer: number | null = null;
let hoverCloseTimer: number | null = null;
let scrollRenderTimer: number | null = null;
let thumbScrollTimer: number | null = null;
let basePageRatio = 1.35;

function setPageCanvas(pageNum: number, el: unknown) {
  if (el instanceof HTMLCanvasElement) pageCanvases.set(pageNum, el);
  else pageCanvases.delete(pageNum);
}

function setPageWrapper(pageNum: number, el: unknown) {
  if (el instanceof HTMLDivElement) pageWrappers.set(pageNum, el);
  else pageWrappers.delete(pageNum);
}

function setThumbCanvas(pageNum: number, el: unknown) {
  if (el instanceof HTMLCanvasElement) thumbCanvases.set(pageNum, el);
  else thumbCanvases.delete(pageNum);
}

function setThumbButton(pageNum: number, el: unknown) {
  if (el instanceof HTMLButtonElement) thumbButtons.set(pageNum, el);
  else thumbButtons.delete(pageNum);
}

function setMinimapTick(pageNum: number, el: unknown) {
  if (el instanceof HTMLSpanElement) minimapTicks.set(pageNum, el);
  else minimapTicks.delete(pageNum);
}

function destroyDoc() {
  for (const task of activePageTasks.values()) {
    try {
      task.cancel();
    } catch {
      // ignore
    }
  }
  activePageTasks.clear();
  renderedPageZoomKey.clear();
  renderingThumbPages.clear();
  pageTextCache.clear();
  pdfSearchMatches.value = [];
  pdfSearchIdx.value = 0;
  pdfSearchToken += 1;
  thumbRenderToken += 1;
  pdfDoc = null;
  if (pdfTask) {
    void pdfTask.destroy().catch(() => {});
    pdfTask = null;
  }
}

function computeCurrentZoomMetrics() {
  const containerW = Math.max(300, (scrollContainerRef.value?.clientWidth ?? 640) - 68);
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const numericZoom =
    props.zoom === "fit" ? null : Math.max(0.3, Math.min(2.5, Number(props.zoom) / 100));
  const key = `${props.zoom}:${Math.round(containerW)}:${dpr}`;
  return { containerW, dpr, numericZoom, key };
}

async function renderSinglePage(p: number, seq: number) {
  const doc = pdfDoc;
  if (!doc || seq !== renderSeq) return;
  const canvas = pageCanvases.get(p);
  if (!canvas) return;
  const { containerW, dpr, numericZoom, key } = computeCurrentZoomMetrics();
  if (renderedPageZoomKey.get(p) === key) return;

  const prevTask = activePageTasks.get(p);
  if (prevTask) {
    try {
      prevTask.cancel();
    } catch {
      // ignore
    }
    activePageTasks.delete(p);
  }
  const page = await doc.getPage(p);
  if (seq !== renderSeq) return;
  const baseViewport = page.getViewport({ scale: 1 });
  const cssScale =
    numericZoom !== null
      ? numericZoom
      : Math.min(2.0, containerW / Math.max(1, baseViewport.width));
  const displayViewport = page.getViewport({ scale: cssScale });
  const pixelViewport = page.getViewport({ scale: cssScale * dpr });

  canvas.width = Math.max(1, Math.floor(pixelViewport.width));
  canvas.height = Math.max(1, Math.floor(pixelViewport.height));
  canvas.style.width = `${Math.floor(displayViewport.width)}px`;
  canvas.style.height = `${Math.floor(displayViewport.height)}px`;

  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  const renderTask = page.render({ canvas, canvasContext: ctx, viewport: pixelViewport });
  activePageTasks.set(p, renderTask);
  try {
    await renderTask.promise;
    if (seq === renderSeq) renderedPageZoomKey.set(p, key);
  } catch (err) {
    const msg = String(err);
    if (!msg.includes("RenderingCancelledException")) {
      console.warn(`[DotPdfCanvasViewer] page ${p} render error:`, err);
    }
  } finally {
    if (activePageTasks.get(p) === renderTask) activePageTasks.delete(p);
  }
}

async function renderVisibleWindowPages(centerPage = currentPage.value, forceReset = false) {
  const doc = pdfDoc;
  if (!doc || pageCount.value <= 0) return;
  if (forceReset) {
    renderedPageZoomKey.clear();
    const { containerW, numericZoom } = computeCurrentZoomMetrics();
    const estW = numericZoom !== null ? Math.round(595 * numericZoom) : Math.round(containerW);
    pagePlaceholderSize.value = {
      width: Math.max(240, estW),
      height: Math.max(240, Math.round(Math.max(240, estW) * basePageRatio)),
    };
  }
  const seq = ++renderSeq;
  await nextTick();
  if (seq !== renderSeq) return;

  const order: number[] = [];
  const pushPage = (p: number) => {
    if (p >= 1 && p <= doc.numPages && !order.includes(p)) order.push(p);
  };
  pushPage(centerPage);
  for (let delta = 1; delta <= 4; delta++) {
    pushPage(centerPage + delta);
    pushPage(centerPage - delta);
  }
  for (const p of order) {
    if (seq !== renderSeq) return;
    await renderSinglePage(p, seq);
  }
}

async function renderThumbPage(p: number) {
  const doc = pdfDoc;
  if (!doc || !thumbRailOpen.value) return;
  const canvas = thumbCanvases.get(p);
  if (!canvas || canvas.dataset.rendered === "1" || renderingThumbPages.has(p)) return;
  renderingThumbPages.add(p);
  try {
    const page = await doc.getPage(p);
    if (pdfDoc !== doc || !thumbRailOpen.value) return;
    const liveCanvas = thumbCanvases.get(p);
    if (!liveCanvas || liveCanvas !== canvas || liveCanvas.dataset.rendered === "1") return;
    const base = page.getViewport({ scale: 1 });
    const scale = 112 / Math.max(1, base.width);
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const vp = page.getViewport({ scale: scale * dpr });
    const cssVp = page.getViewport({ scale });
    liveCanvas.width = Math.max(1, Math.floor(vp.width));
    liveCanvas.height = Math.max(1, Math.floor(vp.height));
    liveCanvas.style.width = `${Math.floor(cssVp.width)}px`;
    liveCanvas.style.height = `${Math.floor(cssVp.height)}px`;
    const ctx = liveCanvas.getContext("2d");
    if (!ctx) return;
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, liveCanvas.width, liveCanvas.height);
    await page.render({ canvas: liveCanvas, canvasContext: ctx, viewport: vp }).promise;
    liveCanvas.dataset.rendered = "1";
  } catch {
    // ignore cancelled thumbnail render
  } finally {
    renderingThumbPages.delete(p);
  }
}

async function renderVisibleThumbnails(centerPage?: number) {
  const doc = pdfDoc;
  if (!doc || !thumbRailOpen.value) return;
  const token = ++thumbRenderToken;
  await nextTick();
  if (token !== thumbRenderToken || !thumbRailOpen.value || pdfDoc !== doc) return;
  const list = thumbListRef.value;
  const targets: number[] = [];
  const add = (p: number) => {
    if (p >= 1 && p <= doc.numPages && !targets.includes(p)) targets.push(p);
  };
  if (list) {
    const listRect = list.getBoundingClientRect();
    const viewTop = listRect.top - 260;
    const viewBottom = listRect.bottom + 360;
    for (let p = 1; p <= doc.numPages; p++) {
      const btn = thumbButtons.get(p);
      if (!btn) continue;
      const r = btn.getBoundingClientRect();
      if (r.bottom >= viewTop && r.top <= viewBottom) {
        add(p);
      }
    }
  }
  if (centerPage) {
    add(centerPage);
    for (let d = 1; d <= 4; d++) {
      add(centerPage + d);
      add(centerPage - d);
    }
  }
  if (targets.length === 0) add(currentPage.value);
  for (const p of targets) {
    if (token !== thumbRenderToken || !thumbRailOpen.value || pdfDoc !== doc) return;
    await renderThumbPage(p);
  }
}

async function scrollThumbRailToCurrent(behavior: ScrollBehavior = "auto") {
  await nextTick();
  const list = thumbListRef.value;
  const btn = thumbButtons.get(currentPage.value);
  if (list && btn) {
    const listRect = list.getBoundingClientRect();
    const btnRect = btn.getBoundingClientRect();
    const targetTop =
      list.scrollTop + (btnRect.top - listRect.top) - (list.clientHeight - btnRect.height) / 2;
    list.scrollTo({ top: Math.max(0, targetTop), behavior });
  }
}

async function scrollMinimapToCurrent() {
  await nextTick();
  const list = minimapListRef.value;
  const tick = minimapTicks.get(currentPage.value);
  if (list && tick) {
    const listRect = list.getBoundingClientRect();
    const tickRect = tick.getBoundingClientRect();
    const targetTop =
      list.scrollTop + (tickRect.top - listRect.top) - (list.clientHeight - tickRect.height) / 2;
    list.scrollTo({ top: Math.max(0, targetTop), behavior: "smooth" });
  }
}

function handleThumbScroll() {
  if (thumbScrollTimer !== null) window.clearTimeout(thumbScrollTimer);
  thumbScrollTimer = window.setTimeout(() => {
    thumbScrollTimer = null;
    void renderVisibleThumbnails();
  }, 60);
}

function loadSavedPdfPage(fileName: string): number {
  try {
    const raw = localStorage.getItem(PDF_PROGRESS_KEY);
    const map = raw ? (JSON.parse(raw) as Record<string, number>) : {};
    const n = map[fileName];
    return typeof n === "number" && Number.isFinite(n) && n >= 1 ? Math.floor(n) : 1;
  } catch {
    return 1;
  }
}

function persistSavedPdfPage(fileName: string, page: number) {
  if (!fileName || page < 1) return;
  try {
    const raw = localStorage.getItem(PDF_PROGRESS_KEY);
    const map = raw ? (JSON.parse(raw) as Record<string, number>) : {};
    map[fileName] = page;
    const keys = Object.keys(map);
    if (keys.length > 120) {
      for (const oldKey of keys.slice(0, keys.length - 120)) {
        delete map[oldKey];
      }
    }
    localStorage.setItem(PDF_PROGRESS_KEY, JSON.stringify(map));
  } catch {
    // ignore storage errors
  }
}

function commitPageJump() {
  const n = Number.parseInt(pageJumpInput.value.trim(), 10);
  if (!Number.isFinite(n) || pageCount.value <= 0) {
    pageJumpInput.value = String(currentPage.value);
    return;
  }
  const clamped = Math.max(1, Math.min(pageCount.value, n));
  pageJumpInput.value = String(clamped);
  jumpToPage(clamped);
}

async function openPdfSearch() {
  pdfSearchOpen.value = true;
  await nextTick();
  pdfSearchInputRef.value?.focus();
  pdfSearchInputRef.value?.select();
}

function closePdfSearch() {
  pdfSearchOpen.value = false;
  pdfSearchQuery.value = "";
  pdfSearchMatches.value = [];
  pdfSearchIdx.value = 0;
  pdfSearchToken += 1;
}

async function runPdfTextSearch() {
  const doc = pdfDoc;
  const q = pdfSearchQuery.value.trim().toLowerCase();
  const token = ++pdfSearchToken;
  pdfSearchMatches.value = [];
  pdfSearchIdx.value = 0;
  if (!doc || !q) {
    pdfSearchBusy.value = false;
    return;
  }
  pdfSearchBusy.value = true;
  const found: Array<{ page: number; snippet: string }> = [];
  try {
    for (let p = 1; p <= doc.numPages; p++) {
      if (token !== pdfSearchToken || pdfDoc !== doc) return;
      let text = pageTextCache.get(p);
      if (text === undefined) {
        const page = await doc.getPage(p);
        if (token !== pdfSearchToken || pdfDoc !== doc) return;
        const tc = await page.getTextContent();
        text = tc.items
          .map((item) => ("str" in item ? String(item.str) : ""))
          .join(" ")
          .replace(/\s+/g, " ");
        pageTextCache.set(p, text);
      }
      const idx = text.toLowerCase().indexOf(q);
      if (idx >= 0) {
        const start = Math.max(0, idx - 18);
        const end = Math.min(text.length, idx + q.length + 28);
        found.push({ page: p, snippet: text.slice(start, end).trim() });
      }
    }
    if (token !== pdfSearchToken) return;
    pdfSearchMatches.value = found;
    if (found.length > 0) {
      pdfSearchIdx.value = 0;
      jumpToPage(found[0].page);
    }
  } finally {
    if (token === pdfSearchToken) pdfSearchBusy.value = false;
  }
}

function stepPdfSearch(delta: number) {
  const total = pdfSearchMatches.value.length;
  if (total === 0) return;
  pdfSearchIdx.value = (pdfSearchIdx.value + delta + total) % total;
  jumpToPage(pdfSearchMatches.value[pdfSearchIdx.value].page);
}

async function loadPdfDocument() {
  const seq = ++docLoadSeq;
  destroyDoc();
  pageCount.value = 0;
  currentPage.value = 1;
  activePin.value = null;
  pinComment.value = "";
  renderError.value = "";
  rendering.value = true;
  try {
    const baseOrigin =
      typeof window !== "undefined" && window.location?.origin && window.location.origin !== "null"
        ? window.location.origin
        : "";
    const task = getDocument({
      data: props.pdfBytes.slice(),
      wasmUrl: `${baseOrigin}/pdfjs/wasm/`,
      iccUrl: `${baseOrigin}/pdfjs/iccs/`,
      cMapUrl: `${baseOrigin}/pdfjs/cmaps/`,
      cMapPacked: true,
      standardFontDataUrl: `${baseOrigin}/pdfjs/standard_fonts/`,
    });
    pdfTask = task;
    const doc = await task.promise;
    if (seq !== docLoadSeq) {
      void task.destroy().catch(() => {});
      return;
    }
    pdfDoc = doc;
    const firstPage = await doc.getPage(1);
    if (seq !== docLoadSeq) return;
    const vp1 = firstPage.getViewport({ scale: 1 });
    basePageRatio = vp1.height / Math.max(1, vp1.width);
    thumbPlaceholderHeight.value = Math.max(72, Math.round(112 * basePageRatio));
    pageCount.value = doc.numPages;
    const savedPage = Math.min(doc.numPages, loadSavedPdfPage(props.fileName));
    resumedFromPage.value = savedPage > 1 ? savedPage : null;
    currentPage.value = savedPage;
    pageJumpInput.value = String(savedPage);
    await renderVisibleWindowPages(savedPage, true);
    if (savedPage > 1) {
      await nextTick();
      pageWrappers.get(savedPage)?.scrollIntoView({ behavior: "auto", block: "start" });
    }
    if (thumbRailOpen.value) {
      await scrollThumbRailToCurrent("auto");
      void renderVisibleThumbnails(savedPage);
    }
  } catch (error) {
    if (seq !== docLoadSeq) return;
    renderError.value = `PDF 渲染失败：${String(error)}`;
  } finally {
    if (seq === docLoadSeq) rendering.value = false;
  }
}

function handleScroll() {
  const container = scrollContainerRef.value;
  if (!container || pageCount.value <= 0) return;
  const midY = container.scrollTop + container.clientHeight * 0.35;
  let bestPage = 1;
  let bestDist = Number.POSITIVE_INFINITY;
  for (let p = 1; p <= pageCount.value; p++) {
    const el = pageWrappers.get(p);
    if (!el) continue;
    const center = el.offsetTop + el.offsetHeight * 0.5;
    const dist = Math.abs(center - midY);
    if (dist < bestDist) {
      bestDist = dist;
      bestPage = p;
    }
  }
  if (bestPage !== currentPage.value) {
    currentPage.value = bestPage;
  }
  if (scrollRenderTimer !== null) window.clearTimeout(scrollRenderTimer);
  scrollRenderTimer = window.setTimeout(() => {
    scrollRenderTimer = null;
    void renderVisibleWindowPages(currentPage.value, false);
  }, 55);
}

function jumpToPage(pageNum: number) {
  const el = pageWrappers.get(pageNum);
  if (!el) return;
  currentPage.value = pageNum;
  el.scrollIntoView({ behavior: "auto", block: "start" });
  void renderVisibleWindowPages(pageNum, false);
}

function openThumbRailHover() {
  if (hoverCloseTimer !== null) {
    window.clearTimeout(hoverCloseTimer);
    hoverCloseTimer = null;
  }
  if (!thumbRailOpen.value) {
    thumbRailOpen.value = true;
    void (async () => {
      await scrollThumbRailToCurrent("auto");
      void renderVisibleThumbnails(currentPage.value);
    })();
  }
}

function scheduleThumbRailClose() {
  if (thumbRailPinned.value) return;
  if (hoverCloseTimer !== null) window.clearTimeout(hoverCloseTimer);
  hoverCloseTimer = window.setTimeout(() => {
    hoverCloseTimer = null;
    if (!thumbRailPinned.value) thumbRailOpen.value = false;
  }, 220);
}

function toggleThumbRailPin() {
  thumbRailPinned.value = !thumbRailPinned.value;
  thumbRailOpen.value = thumbRailPinned.value;
  if (thumbRailOpen.value) {
    void (async () => {
      await scrollThumbRailToCurrent("auto");
      void renderVisibleThumbnails(currentPage.value);
    })();
  }
}

async function handlePageClick(pageNum: number, event: MouseEvent) {
  if (!props.annotateMode) return;
  const canvas = pageCanvases.get(pageNum);
  if (!canvas) return;
  const rect = canvas.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return;
  const xPct = Math.max(0.02, Math.min(0.98, (event.clientX - rect.left) / rect.width));
  const yPct = Math.max(0.02, Math.min(0.98, (event.clientY - rect.top) / rect.height));
  activePin.value = { pageNumber: pageNum, xPct, yPct };
  pinComment.value = "";
  await nextTick();
  pinInputRef.value?.focus();
}

function buildPinRegionUpload(pin: ActivePin): DotRoomUploadInput | undefined {
  const src = pageCanvases.get(pin.pageNumber);
  if (!src || src.width <= 0 || src.height <= 0) return undefined;
  const cropW = Math.min(src.width, Math.max(360, Math.round(src.width * 0.72)));
  const cropH = Math.min(src.height, Math.max(240, Math.round(src.height * 0.36)));
  const cx = Math.round(pin.xPct * src.width);
  const cy = Math.round(pin.yPct * src.height);
  const sx = Math.max(0, Math.min(src.width - cropW, cx - Math.round(cropW / 2)));
  const sy = Math.max(0, Math.min(src.height - cropH, cy - Math.round(cropH / 2)));

  const out = document.createElement("canvas");
  out.width = cropW;
  out.height = cropH;
  const ctx = out.getContext("2d");
  if (!ctx) return undefined;
  ctx.drawImage(src, sx, sy, cropW, cropH, 0, 0, cropW, cropH);
  // Draw subtle blue pin ring so Dot sees exact clicked location
  const relX = cx - sx;
  const relY = cy - sy;
  ctx.beginPath();
  ctx.arc(relX, relY, 12, 0, Math.PI * 2);
  ctx.fillStyle = "rgba(43, 127, 255, 0.35)";
  ctx.fill();
  ctx.lineWidth = 3;
  ctx.strokeStyle = "#2b7fff";
  ctx.stroke();

  const dataUrl = out.toDataURL("image/png");
  const comma = dataUrl.indexOf(",");
  if (comma < 0) return undefined;
  const baseName = props.fileName.replace(/\.[^.]+$/, "");
  return {
    name: `${baseName}-p${pin.pageNumber}-pin.png`,
    mimeType: "image/png",
    dataBase64: dataUrl.slice(comma + 1),
  };
}

function submitActivePin() {
  const pin = activePin.value;
  const text = pinComment.value.trim();
  if (!pin || !text || props.sendingChange) return;
  const cropUpload = buildPinRegionUpload(pin);
  emit("submitPinChange", {
    pageNumber: pin.pageNumber,
    xPct: pin.xPct,
    yPct: pin.yPct,
    instruction: text,
    cropUpload,
  });
  activePin.value = null;
  pinComment.value = "";
  emit("update:annotateMode", false);
}

function cancelAnnotate() {
  activePin.value = null;
  pinComment.value = "";
  emit("update:annotateMode", false);
}

watch(
  () => props.pdfBytes,
  () => {
    void loadPdfDocument();
  },
  { immediate: true },
);

watch(
  () => props.zoom,
  () => {
    void renderVisibleWindowPages(currentPage.value, true);
  },
);

watch(currentPage, (page) => {
  pageJumpInput.value = String(page);
  persistSavedPdfPage(props.fileName, page);
  void scrollMinimapToCurrent();
  if (thumbRailOpen.value) {
    void scrollThumbRailToCurrent("smooth");
    void renderVisibleThumbnails(page);
  }
});

watch(thumbRailOpen, (open) => {
  if (!open) {
    thumbRenderToken += 1;
    renderingThumbPages.clear();
  }
});

watch(
  () => props.annotateMode,
  (val) => {
    if (!val) {
      activePin.value = null;
      pinComment.value = "";
    }
  },
);

onMounted(() => {
  if (scrollContainerRef.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => {
      if (props.zoom !== "fit") return;
      if (resizeTimer !== null) window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(() => {
        resizeTimer = null;
        void renderVisibleWindowPages(currentPage.value, true);
      }, 140);
    });
    resizeObserver.observe(scrollContainerRef.value);
  }
});

onBeforeUnmount(() => {
  docLoadSeq += 1;
  renderSeq += 1;
  if (resizeTimer !== null) window.clearTimeout(resizeTimer);
  if (hoverCloseTimer !== null) window.clearTimeout(hoverCloseTimer);
  if (scrollRenderTimer !== null) window.clearTimeout(scrollRenderTimer);
  if (thumbScrollTimer !== null) window.clearTimeout(thumbScrollTimer);
  resizeObserver?.disconnect();
  destroyDoc();
});
</script>

<template>
  <div class="relative flex h-full min-h-0 flex-1 overflow-hidden bg-[#10131c]">
    <!-- Floating Top-Right PDF Navigation & Full-Text Search Bar -->
    <div
      v-if="pageCount > 0"
      class="absolute right-4 top-3 z-30 flex items-center gap-1.5 rounded-full border border-[var(--ui-line-strong)] bg-[#141824] px-2.5 py-1 text-[11px] text-[var(--ui-text-secondary)] shadow-xl"
    >
      <template v-if="pdfSearchOpen">
        <Search :size="12" class="shrink-0 text-[var(--ui-accent)]" />
        <input
          ref="pdfSearchInputRef"
          v-model="pdfSearchQuery"
          type="text"
          placeholder="搜索 PDF 关键词 (Enter)"
          class="w-36 bg-transparent text-[11px] text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
          @keydown.enter.prevent="runPdfTextSearch"
          @keydown.escape.prevent="closePdfSearch"
        />
        <LoaderCircle v-if="pdfSearchBusy" :size="12" class="animate-spin text-[var(--ui-accent)]" />
        <span v-else-if="pdfSearchQuery.trim()" class="font-mono text-[10.5px] text-[var(--ui-text-muted)]">
          {{
            pdfSearchMatches.length
              ? `${pdfSearchIdx + 1}/${pdfSearchMatches.length} (P.${pdfSearchMatches[pdfSearchIdx]?.page})`
              : "0 处"
          }}
        </span>
        <button
          type="button"
          class="ui-icon-button h-5 w-5"
          :disabled="!pdfSearchMatches.length"
          title="上一处匹配"
          @click="stepPdfSearch(-1)"
        >
          <ArrowUp :size="11" />
        </button>
        <button
          type="button"
          class="ui-icon-button h-5 w-5"
          :disabled="!pdfSearchMatches.length"
          title="下一处匹配"
          @click="stepPdfSearch(1)"
        >
          <ArrowDown :size="11" />
        </button>
        <button type="button" class="ui-icon-button h-5 w-5" title="关闭搜索" @click="closePdfSearch">
          <X :size="11" />
        </button>
      </template>
      <template v-else>
        <button
          type="button"
          class="inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 text-[11px] hover:bg-[#1f2638] hover:text-[var(--ui-text)]"
          title="在当前 PDF 中搜索文字"
          @click="openPdfSearch"
        >
          <Search :size="12" />
          <span>搜词</span>
        </button>
        <span class="h-3 w-px bg-[var(--ui-line)]" />
        <label class="inline-flex items-center gap-1 font-mono text-[11px]" title="输入页码按 Enter 直接跳转">
          <input
            v-model="pageJumpInput"
            type="text"
            inputmode="numeric"
            class="w-9 rounded-md border border-[var(--ui-line)] bg-[#0c0f17] px-1 py-0.5 text-center font-mono text-[11px] text-[var(--ui-text)] outline-none focus:border-[var(--ui-accent)]"
            @keydown.enter.prevent="commitPageJump"
            @blur="commitPageJump"
          />
          <span class="text-[var(--ui-text-muted)]">/ {{ pageCount }}</span>
        </label>
        <span
          v-if="resumedFromPage && resumedFromPage === currentPage"
          class="rounded-full bg-[var(--ui-accent-soft)] px-1.5 py-0.5 text-[10px] text-[var(--ui-accent)]"
        >
          已续读
        </span>
      </template>
    </div>

    <!-- Left-edge Page Minimap Bars (hover/click expands Thumbnail Drawer) -->
    <div
      v-if="pageCount > 1 && !thumbRailOpen"
      ref="minimapListRef"
      class="dot-hide-scrollbar absolute left-2 top-1/2 z-20 flex max-h-[260px] -translate-y-1/2 cursor-pointer flex-col gap-1.5 overflow-y-auto rounded-xl px-1.5 py-2 transition hover:bg-[#1a1f2e]/80"
      :title="`共 ${pageCount} 页（当前第 ${currentPage} 页，悬停或点击展开缩略图）`"
      @mouseenter="openThumbRailHover"
      @click="toggleThumbRailPin"
    >
      <span
        v-for="p in pageCount"
        :key="`tick-${p}`"
        :ref="(el) => setMinimapTick(p, el)"
        class="block h-[2.5px] shrink-0 rounded-full transition-all"
        :class="
          p === currentPage
            ? 'w-5 bg-[var(--ui-accent)]'
            : 'w-2.5 bg-[var(--ui-text-muted)]/55'
        "
      />
    </div>

    <!-- Expandable Floating Page Thumbnail Drawer (matches official 6 pages rail) -->
    <aside
      v-if="pageCount > 1 && thumbRailOpen"
      class="z-30 flex w-44 shrink-0 flex-col border-r border-[var(--ui-line)] bg-[#141824] shadow-2xl"
      :class="thumbRailPinned ? 'relative' : 'absolute bottom-3 left-2 top-3 rounded-2xl border'"
      @mouseenter="openThumbRailHover"
      @mouseleave="scheduleThumbRailClose"
    >
      <div class="flex items-center justify-between border-b border-[var(--ui-line)] px-3 py-2 text-[11px] font-medium text-[var(--ui-text-secondary)]">
        <span>第 {{ currentPage }} / {{ pageCount }} 页</span>
        <button
          type="button"
          class="ui-icon-button h-6 w-6"
          :title="thumbRailPinned ? '取消固定缩略图' : '固定缩略图侧栏'"
          @click="toggleThumbRailPin"
        >
          <PanelLeftClose v-if="thumbRailPinned" :size="12.5" />
          <PanelLeftOpen v-else :size="12.5" />
        </button>
      </div>
      <div
        ref="thumbListRef"
        class="dot-hide-scrollbar relative min-h-0 flex-1 space-y-2 overflow-y-auto p-2"
        @scroll="handleThumbScroll"
      >
        <button
          v-for="p in pageCount"
          :key="`thumb-${p}`"
          :ref="(el) => setThumbButton(p, el)"
          type="button"
          class="flex w-full items-start gap-2 rounded-xl border p-1.5 text-left transition"
          :class="
            p === currentPage
              ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)]'
              : 'border-transparent hover:border-[var(--ui-line)] hover:bg-[#1c2234]'
          "
          @click="jumpToPage(p)"
        >
          <span
            class="w-6 shrink-0 pt-0.5 text-right font-mono text-[10.5px]"
            :class="p === currentPage ? 'font-semibold text-[var(--ui-accent)]' : 'text-[var(--ui-text-muted)]'"
          >
            {{ p }}
          </span>
          <div
            class="overflow-hidden rounded-md border border-[var(--ui-line)] bg-white shadow-sm"
            :style="{ width: '112px', minHeight: `${thumbPlaceholderHeight}px` }"
          >
            <canvas :ref="(el) => setThumbCanvas(p, el)" class="block max-w-full" />
          </div>
        </button>
      </div>
    </aside>

    <!-- Main Scrollable PDF Pages Stack -->
    <div
      ref="scrollContainerRef"
      class="relative min-h-0 flex-1 overflow-auto px-7 py-5"
      @scroll="handleScroll"
    >
      <div
        v-if="rendering && pageCount === 0"
        class="flex h-full flex-col items-center justify-center gap-2 text-xs text-[var(--ui-text-muted)]"
      >
        <LoaderCircle :size="20" class="animate-spin text-[var(--ui-accent)]" />
        <span>正在渲染 PDF 页面…</span>
      </div>

      <div
        v-else-if="renderError"
        class="mx-auto mt-10 max-w-md rounded-2xl border border-[var(--ui-danger)]/40 bg-[var(--ui-danger-soft)] p-4 text-center text-xs text-[var(--ui-danger)]"
      >
        {{ renderError }}
      </div>

      <div v-else class="mx-auto flex flex-col items-center gap-4 pb-16">
        <div
          v-for="p in pageCount"
          :key="`page-${p}`"
          :ref="(el) => setPageWrapper(p, el)"
          class="relative rounded-xl border border-[var(--ui-line)] bg-white shadow-xl"
          :class="annotateMode ? 'cursor-crosshair ring-1 ring-[var(--ui-accent)]/50' : ''"
          :style="{
            minWidth: `${pagePlaceholderSize.width}px`,
            minHeight: `${pagePlaceholderSize.height}px`,
          }"
        >
          <canvas
            :ref="(el) => setPageCanvas(p, el)"
            class="block rounded-xl"
            @click="handlePageClick(p, $event)"
          />

          <!-- Subtle Page Number Pill -->
          <span class="pointer-events-none absolute bottom-2 right-2.5 rounded-full bg-black/55 px-2 py-0.5 font-mono text-[10px] text-white/90">
            {{ p }} / {{ pageCount }}
          </span>

          <!-- Dropped Blue Pin + Inline Floating Comment Bubble -->
          <template v-if="activePin && activePin.pageNumber === p">
            <div
              class="pointer-events-none absolute z-20 h-6 w-6 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white bg-[#2b7fff] shadow-lg ring-4 ring-[#2b7fff]/30"
              :style="{
                left: `${activePin.xPct * 100}%`,
                top: `${activePin.yPct * 100}%`,
              }"
            />

            <div
              class="absolute z-30 flex w-72 items-center gap-1.5 rounded-full border border-[var(--ui-line-strong)] bg-[#141824] p-1.5 pl-3 shadow-2xl"
              :style="{
                left: `${Math.min(72, Math.max(28, activePin.xPct * 100))}%`,
                top: `${Math.max(8, activePin.yPct * 100 - 8)}%`,
                transform: 'translate(-50%, -100%)',
              }"
              @click.stop
            >
              <input
                ref="pinInputRef"
                v-model="pinComment"
                type="text"
                placeholder="描述要修改的内容或提问…"
                class="min-w-0 flex-1 bg-transparent text-xs text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
                @keydown.enter.prevent="submitActivePin"
                @keydown.escape.prevent="activePin = null"
              />
              <button
                type="button"
                class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)] transition hover:opacity-90 disabled:opacity-40"
                :disabled="!pinComment.trim() || sendingChange"
                title="发送给 Dot 修改"
                @click="submitActivePin"
              >
                <LoaderCircle v-if="sendingChange" :size="13" class="animate-spin" />
                <Check v-else :size="14" />
              </button>
              <button
                type="button"
                class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-[var(--ui-text-muted)] hover:bg-[#22283c] hover:text-[var(--ui-text)]"
                title="移除标记点"
                @click="activePin = null"
              >
                <X :size="12" />
              </button>
            </div>
          </template>
        </div>
      </div>
    </div>

    <!-- Bottom Floating Pill when Pin-Annotation Mode is active -->
    <div
      v-if="annotateMode"
      class="absolute bottom-4 left-1/2 z-30 flex -translate-x-1/2 items-center gap-3 rounded-full border border-[var(--ui-line-strong)] bg-[#141824]/95 px-4 py-2 text-xs text-[var(--ui-text)] shadow-2xl backdrop-blur-md"
    >
      <span class="font-medium">点选 PDF 任意位置提出修改意见</span>
      <button
        type="button"
        class="rounded-full bg-[#242a3d] px-2.5 py-0.5 text-[11px] text-[var(--ui-text-secondary)] transition hover:bg-[#2f3750] hover:text-[var(--ui-text)]"
        @click="cancelAnnotate"
      >
        取消
      </button>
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
</style>
