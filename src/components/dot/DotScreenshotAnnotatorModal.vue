<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import {
  ArrowUpRight,
  Check,
  Crop,
  PenTool,
  RotateCcw,
  Square,
  Undo2,
} from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import ModalDialog from "$src/components/ui/ModalDialog.vue";
import type { DotRoomUploadInput } from "$lib/api/dot-accounts";

type DrawTool = "crop" | "rect" | "arrow" | "pen";

type DrawOp =
  | { kind: "rect"; x1: number; y1: number; x2: number; y2: number; color: string }
  | { kind: "arrow"; x1: number; y1: number; x2: number; y2: number; color: string }
  | { kind: "pen"; points: Array<{ x: number; y: number }>; color: string };

const props = defineProps<{
  open: boolean;
  imageSrc: string;
  fileName: string;
}>();

const emit = defineEmits<{
  close: [];
  confirm: [upload: DotRoomUploadInput];
}>();

const canvasRef = ref<HTMLCanvasElement | null>(null);
const activeTool = ref<DrawTool>("crop");
const drawColor = ref("#ef4444");
const ops = ref<DrawOp[]>([]);
const cropRect = ref<{ x: number; y: number; w: number; h: number } | null>(null);

let loadedImg: HTMLImageElement | null = null;
let dragging = false;
let startPt = { x: 0, y: 0 };
let currentPt = { x: 0, y: 0 };
let activePenPoints: Array<{ x: number; y: number }> = [];

function drawArrowHead(
  ctx: CanvasRenderingContext2D,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  headLen: number,
) {
  const angle = Math.atan2(y2 - y1, x2 - x1);
  ctx.beginPath();
  ctx.moveTo(x2, y2);
  ctx.lineTo(x2 - headLen * Math.cos(angle - Math.PI / 6), y2 - headLen * Math.sin(angle - Math.PI / 6));
  ctx.moveTo(x2, y2);
  ctx.lineTo(x2 - headLen * Math.cos(angle + Math.PI / 6), y2 - headLen * Math.sin(angle + Math.PI / 6));
  ctx.stroke();
}

function drawOpOnContext(ctx: CanvasRenderingContext2D, op: DrawOp, lineWidth: number) {
  ctx.save();
  ctx.strokeStyle = op.color;
  ctx.lineWidth = lineWidth;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  if (op.kind === "rect") {
    const x = Math.min(op.x1, op.x2);
    const y = Math.min(op.y1, op.y2);
    const w = Math.abs(op.x2 - op.x1);
    const h = Math.abs(op.y2 - op.y1);
    ctx.strokeRect(x, y, w, h);
  } else if (op.kind === "arrow") {
    ctx.beginPath();
    ctx.moveTo(op.x1, op.y1);
    ctx.lineTo(op.x2, op.y2);
    ctx.stroke();
    drawArrowHead(ctx, op.x1, op.y1, op.x2, op.y2, lineWidth * 4.5);
  } else if (op.kind === "pen" && op.points.length > 1) {
    ctx.beginPath();
    ctx.moveTo(op.points[0].x, op.points[0].y);
    for (let i = 1; i < op.points.length; i++) {
      ctx.lineTo(op.points[i].x, op.points[i].y);
    }
    ctx.stroke();
  }
  ctx.restore();
}

function redrawCanvas() {
  const canvas = canvasRef.value;
  const img = loadedImg;
  if (!canvas || !img) return;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
  const lw = Math.max(3, Math.round(canvas.width / 360));

  for (const op of ops.value) {
    drawOpOnContext(ctx, op, lw);
  }

  if (dragging) {
    if (activeTool.value === "rect") {
      drawOpOnContext(
        ctx,
        { kind: "rect", x1: startPt.x, y1: startPt.y, x2: currentPt.x, y2: currentPt.y, color: drawColor.value },
        lw,
      );
    } else if (activeTool.value === "arrow") {
      drawOpOnContext(
        ctx,
        { kind: "arrow", x1: startPt.x, y1: startPt.y, x2: currentPt.x, y2: currentPt.y, color: drawColor.value },
        lw,
      );
    } else if (activeTool.value === "pen" && activePenPoints.length > 1) {
      drawOpOnContext(ctx, { kind: "pen", points: activePenPoints, color: drawColor.value }, lw);
    }
  }

  const crop =
    dragging && activeTool.value === "crop"
      ? {
          x: Math.min(startPt.x, currentPt.x),
          y: Math.min(startPt.y, currentPt.y),
          w: Math.abs(currentPt.x - startPt.x),
          h: Math.abs(currentPt.y - startPt.y),
        }
      : cropRect.value;

  if (crop && crop.w > 8 && crop.h > 8) {
    ctx.save();
    ctx.fillStyle = "rgba(0, 0, 0, 0.48)";
    ctx.fillRect(0, 0, canvas.width, crop.y);
    ctx.fillRect(0, crop.y + crop.h, canvas.width, canvas.height - (crop.y + crop.h));
    ctx.fillRect(0, crop.y, crop.x, crop.h);
    ctx.fillRect(crop.x + crop.w, crop.y, canvas.width - (crop.x + crop.w), crop.h);
    ctx.strokeStyle = "#60a5fa";
    ctx.lineWidth = Math.max(2, lw);
    ctx.setLineDash([8, 5]);
    ctx.strokeRect(crop.x, crop.y, crop.w, crop.h);
    ctx.restore();
  }
}

function canvasPointFromEvent(event: MouseEvent): { x: number; y: number } {
  const canvas = canvasRef.value;
  if (!canvas) return { x: 0, y: 0 };
  const rect = canvas.getBoundingClientRect();
  const scaleX = canvas.width / Math.max(1, rect.width);
  const scaleY = canvas.height / Math.max(1, rect.height);
  return {
    x: Math.max(0, Math.min(canvas.width, (event.clientX - rect.left) * scaleX)),
    y: Math.max(0, Math.min(canvas.height, (event.clientY - rect.top) * scaleY)),
  };
}

function onPointerDown(event: MouseEvent) {
  if (event.button !== 0 || !loadedImg) return;
  dragging = true;
  startPt = canvasPointFromEvent(event);
  currentPt = { ...startPt };
  if (activeTool.value === "pen") {
    activePenPoints = [{ ...startPt }];
  }
  redrawCanvas();
}

function onPointerMove(event: MouseEvent) {
  if (!dragging) return;
  currentPt = canvasPointFromEvent(event);
  if (activeTool.value === "pen") {
    activePenPoints.push({ ...currentPt });
  }
  redrawCanvas();
}

function onPointerUp() {
  if (!dragging) return;
  dragging = false;
  const dx = Math.abs(currentPt.x - startPt.x);
  const dy = Math.abs(currentPt.y - startPt.y);
  if (activeTool.value === "crop") {
    if (dx > 16 && dy > 16) {
      cropRect.value = {
        x: Math.min(startPt.x, currentPt.x),
        y: Math.min(startPt.y, currentPt.y),
        w: dx,
        h: dy,
      };
    }
  } else if (activeTool.value === "rect" && (dx > 6 || dy > 6)) {
    ops.value.push({
      kind: "rect",
      x1: startPt.x,
      y1: startPt.y,
      x2: currentPt.x,
      y2: currentPt.y,
      color: drawColor.value,
    });
  } else if (activeTool.value === "arrow" && (dx > 6 || dy > 6)) {
    ops.value.push({
      kind: "arrow",
      x1: startPt.x,
      y1: startPt.y,
      x2: currentPt.x,
      y2: currentPt.y,
      color: drawColor.value,
    });
  } else if (activeTool.value === "pen" && activePenPoints.length > 2) {
    ops.value.push({ kind: "pen", points: [...activePenPoints], color: drawColor.value });
  }
  activePenPoints = [];
  redrawCanvas();
}

function undoLast() {
  if (ops.value.length > 0) {
    ops.value.pop();
  } else if (cropRect.value) {
    cropRect.value = null;
  }
  redrawCanvas();
}

function resetAll() {
  ops.value = [];
  cropRect.value = null;
  redrawCanvas();
}

function handleConfirm() {
  const img = loadedImg;
  if (!img) return;
  const baseCanvas = document.createElement("canvas");
  baseCanvas.width = img.naturalWidth;
  baseCanvas.height = img.naturalHeight;
  const baseCtx = baseCanvas.getContext("2d");
  if (!baseCtx) return;
  baseCtx.drawImage(img, 0, 0);
  const lw = Math.max(3, Math.round(baseCanvas.width / 360));
  for (const op of ops.value) {
    drawOpOnContext(baseCtx, op, lw);
  }

  const crop = cropRect.value;
  const outCanvas = document.createElement("canvas");
  if (crop && crop.w > 16 && crop.h > 16) {
    outCanvas.width = Math.round(crop.w);
    outCanvas.height = Math.round(crop.h);
    const outCtx = outCanvas.getContext("2d");
    outCtx?.drawImage(
      baseCanvas,
      Math.round(crop.x),
      Math.round(crop.y),
      Math.round(crop.w),
      Math.round(crop.h),
      0,
      0,
      Math.round(crop.w),
      Math.round(crop.h),
    );
  } else {
    outCanvas.width = baseCanvas.width;
    outCanvas.height = baseCanvas.height;
    outCanvas.getContext("2d")?.drawImage(baseCanvas, 0, 0);
  }

  const dataUrl = outCanvas.toDataURL("image/png");
  const base64 = dataUrl.includes(",") ? dataUrl.split(",")[1] : dataUrl;
  emit("confirm", {
    name: props.fileName.endsWith(".png") ? props.fileName : `${props.fileName}.png`,
    mimeType: "image/png",
    dataBase64: base64,
  });
}

watch(
  () => [props.open, props.imageSrc] as const,
  async ([open, src]) => {
    if (!open || !src) return;
    ops.value = [];
    cropRect.value = null;
    activeTool.value = "crop";
    await nextTick();
    const img = new Image();
    img.onload = () => {
      loadedImg = img;
      const canvas = canvasRef.value;
      if (!canvas) return;
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      redrawCanvas();
    };
    img.src = src;
  },
  { immediate: true },
);
</script>

<template>
  <ModalDialog
    :open="open"
    title="截图框选与标注"
    description="拖拽裁剪重点区域，或用红框、箭头、画笔圈出关键处，点击「附带到输入框」直发 Dot。"
    @close="emit('close')"
  >
    <div class="space-y-3 text-xs">
      <div class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--ui-line)] bg-[var(--ui-surface-subtle)] p-2">
        <div class="flex flex-wrap items-center gap-1">
          <button
            v-for="item in [
              { id: 'crop', label: '框选裁剪', icon: Crop },
              { id: 'rect', label: '红框', icon: Square },
              { id: 'arrow', label: '箭头', icon: ArrowUpRight },
              { id: 'pen', label: '画笔', icon: PenTool },
            ] as const"
            :key="item.id"
            type="button"
            class="inline-flex h-7 items-center gap-1 rounded-full border px-2.5 text-[11px] transition"
            :class="
              activeTool === item.id
                ? 'border-[var(--ui-accent)] bg-[var(--ui-accent-soft)] font-medium text-[var(--ui-accent)]'
                : 'border-[var(--ui-line)] bg-[var(--ui-surface)] text-[var(--ui-text-secondary)] hover:text-[var(--ui-text)]'
            "
            @click="activeTool = item.id"
          >
            <component :is="item.icon" :size="12" />
            <span>{{ item.label }}</span>
          </button>
        </div>

        <div class="flex items-center gap-1.5">
          <button
            v-for="c in ['#ef4444', '#f59e0b', '#22c55e', '#3b82f6']"
            :key="c"
            type="button"
            class="h-4.5 w-4.5 rounded-full border-2 transition"
            :style="{ backgroundColor: c }"
            :class="drawColor === c ? 'scale-110 border-white' : 'border-transparent opacity-75'"
            @click="drawColor = c"
          />
          <span class="mx-0.5 h-4 w-px bg-[var(--ui-line)]" />
          <button
            type="button"
            class="ui-icon-button h-7 w-7"
            title="撤销上一步"
            @click="undoLast"
          >
            <Undo2 :size="13" />
          </button>
          <button
            type="button"
            class="ui-icon-button h-7 w-7"
            title="清空全部裁剪与标注"
            @click="resetAll"
          >
            <RotateCcw :size="13" />
          </button>
        </div>
      </div>

      <div class="flex max-h-[60vh] items-center justify-center overflow-auto rounded-xl border border-[var(--ui-line)] bg-[#0b0e16] p-2">
        <canvas
          ref="canvasRef"
          class="max-h-[56vh] max-w-full cursor-crosshair rounded-lg shadow-lg"
          @mousedown="onPointerDown"
          @mousemove="onPointerMove"
          @mouseup="onPointerUp"
          @mouseleave="onPointerUp"
        />
      </div>

      <div class="flex items-center justify-between gap-2">
        <span class="text-[11px] text-[var(--ui-text-muted)]">
          {{ cropRect ? `已框选 ${Math.round(cropRect.w)} × ${Math.round(cropRect.h)} px` : "未框选裁剪时将发送完整标注图" }}
        </span>
        <div class="flex items-center gap-2">
          <BaseButton variant="secondary" size="sm" @click="emit('close')">取消</BaseButton>
          <BaseButton variant="primary" size="sm" @click="handleConfirm">
            <Check :size="13" />
            <span>附带到输入框</span>
          </BaseButton>
        </div>
      </div>
    </div>
  </ModalDialog>
</template>
