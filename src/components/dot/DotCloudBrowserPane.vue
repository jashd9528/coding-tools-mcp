<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import {
  Globe,
  Hand,
  LoaderCircle,
  Maximize2,
  Minimize2,
  RefreshCw,
  Undo2,
  X,
} from "@lucide/vue";
import BaseButton from "$src/components/ui/BaseButton.vue";
import { negotiateDotCloudBrowserSdp } from "$lib/api/dot-accounts";

const props = defineProps<{
  accountId: string;
  dotId: string | null;
  dotName: string;
}>();

const emit = defineEmits<{
  close: [];
}>();

type ConnState = "connecting" | "streaming" | "error";
type ControlMode = "observe" | "requesting" | "control";

const connState = ref<ConnState>("connecting");
const controlMode = ref<ControlMode>("observe");
const errorMessage = ref("");
const expanded = ref(false);
const videoRef = ref<HTMLVideoElement | null>(null);
const stageRef = ref<HTMLDivElement | null>(null);

let pc: RTCPeerConnection | null = null;
let dc: RTCDataChannel | null = null;
let remoteStream: MediaStream | null = null;
let connectSeq = 0;
let wheelThrottle = false;

const SPECIAL_KEYSYMS: Record<string, number> = {
  Backspace: 0xff08,
  Tab: 0xff09,
  Enter: 0xff0d,
  Escape: 0xff1b,
  Delete: 0xffff,
  Home: 0xff50,
  ArrowLeft: 0xff51,
  ArrowUp: 0xff52,
  ArrowRight: 0xff53,
  ArrowDown: 0xff54,
  PageUp: 0xff55,
  PageDown: 0xff56,
  End: 0xff57,
  Insert: 0xff63,
  F1: 0xffbe,
  F2: 0xffbf,
  F3: 0xffc0,
  F4: 0xffc1,
  F5: 0xffc2,
  F6: 0xffc3,
  F7: 0xffc4,
  F8: 0xffc5,
  F9: 0xffc6,
  F10: 0xffc7,
  F11: 0xffc8,
  F12: 0xffc9,
  Shift: 0xffe1,
  Control: 0xffe3,
  Meta: 0xffe7,
  Alt: 0xffe9,
  CapsLock: 0xffe5,
};

function keyEventToKeysym(event: KeyboardEvent): number | null {
  if (event.key in SPECIAL_KEYSYMS) return SPECIAL_KEYSYMS[event.key];
  if (event.key.length === 1) {
    const code = event.key.codePointAt(0);
    if (code === undefined) return null;
    if (code >= 0x20 && code <= 0x7e) return code;
    if (code >= 0xa0 && code <= 0xff) return code;
    return 0x01000000 | code;
  }
  return null;
}

function cleanupConnection() {
  if (dc) {
    try {
      dc.close();
    } catch {
      // ignore
    }
    dc = null;
  }
  if (pc) {
    try {
      pc.close();
    } catch {
      // ignore
    }
    pc = null;
  }
  remoteStream = null;
  if (videoRef.value) {
    videoRef.value.srcObject = null;
  }
  controlMode.value = "observe";
}

function sendBinaryMouseMove(x: number, y: number) {
  if (controlMode.value !== "control" || dc?.readyState !== "open") return;
  const buf = new ArrayBuffer(7);
  const view = new DataView(buf);
  view.setUint8(0, 1);
  view.setUint16(1, 4, true);
  view.setUint16(3, Math.max(0, Math.round(x)), true);
  view.setUint16(5, Math.max(0, Math.round(y)), true);
  dc.send(buf);
}

function sendBinaryWheel(dx: number, dy: number) {
  if (controlMode.value !== "control" || dc?.readyState !== "open") return;
  const buf = new ArrayBuffer(7);
  const view = new DataView(buf);
  view.setUint8(0, 2);
  view.setUint16(1, 4, true);
  view.setInt16(3, Math.max(-10, Math.min(10, Math.round(dx))), true);
  view.setInt16(5, Math.max(-10, Math.min(10, Math.round(dy))), true);
  dc.send(buf);
}

function sendBinaryKeyOrButton(down: boolean, key: number) {
  if (controlMode.value !== "control" || dc?.readyState !== "open") return;
  const buf = new ArrayBuffer(11);
  const view = new DataView(buf);
  view.setUint8(0, down ? 3 : 4);
  view.setUint16(1, 8, true);
  view.setBigUint64(3, BigInt(key), true);
  dc.send(buf);
}

function getScaledVideoCoords(event: MouseEvent): { x: number; y: number } | null {
  const video = videoRef.value;
  if (!video || video.videoWidth <= 0 || video.videoHeight <= 0) return null;
  const rect = video.getBoundingClientRect();
  const scale = Math.min(rect.width / video.videoWidth, rect.height / video.videoHeight);
  const contentW = video.videoWidth * scale;
  const contentH = video.videoHeight * scale;
  const offsetX = (rect.width - contentW) / 2;
  const offsetY = (rect.height - contentH) / 2;
  const localX = event.clientX - rect.left - offsetX;
  const localY = event.clientY - rect.top - offsetY;
  const clampedX = Math.max(0, Math.min(contentW, localX));
  const clampedY = Math.max(0, Math.min(contentH, localY));
  return {
    x: Math.round((video.videoWidth / contentW) * clampedX),
    y: Math.round((video.videoHeight / contentH) * clampedY),
  };
}

function handleVideoMouseMove(event: MouseEvent) {
  if (controlMode.value !== "control") return;
  const pt = getScaledVideoCoords(event);
  if (pt) sendBinaryMouseMove(pt.x, pt.y);
}

function handleVideoMouseDown(event: MouseEvent) {
  if (controlMode.value !== "control") return;
  event.preventDefault();
  stageRef.value?.focus();
  const pt = getScaledVideoCoords(event);
  if (pt) sendBinaryMouseMove(pt.x, pt.y);
  sendBinaryKeyOrButton(true, event.button + 1);
}

function handleVideoMouseUp(event: MouseEvent) {
  if (controlMode.value !== "control") return;
  event.preventDefault();
  sendBinaryKeyOrButton(false, event.button + 1);
}

function handleVideoWheel(event: WheelEvent) {
  if (controlMode.value !== "control") return;
  event.preventDefault();
  const pt = getScaledVideoCoords(event);
  if (pt) sendBinaryMouseMove(pt.x, pt.y);
  if (wheelThrottle) return;
  wheelThrottle = true;
  let dx = event.deltaX;
  let dy = event.deltaY;
  if (event.deltaMode !== 0) {
    dx *= 19;
    dy *= 19;
  }
  // Neko remote desktop uses inverted scroll polarity relative to browser WheelEvent.
  sendBinaryWheel(-dx, -dy);
  window.setTimeout(() => {
    wheelThrottle = false;
  }, 80);
}

async function handleStageKeyDown(event: KeyboardEvent) {
  if (controlMode.value !== "control") return;
  const sym = keyEventToKeysym(event);
  if (sym === null) return;
  event.preventDefault();
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "v" && dc?.readyState === "open") {
    try {
      const clip = await navigator.clipboard.readText();
      if (clip) {
        dc.send(JSON.stringify({ event: "control/clipboard", text: clip }));
      }
    } catch {
      // ignore clipboard read failures
    }
  }
  sendBinaryKeyOrButton(true, sym);
}

function handleStageKeyUp(event: KeyboardEvent) {
  if (controlMode.value !== "control") return;
  const sym = keyEventToKeysym(event);
  if (sym === null) return;
  event.preventDefault();
  sendBinaryKeyOrButton(false, sym);
}

function requestControl() {
  if (dc?.readyState !== "open") return;
  controlMode.value = "requesting";
  const requestId =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID()
      : `req_${Date.now()}`;
  dc.send(JSON.stringify({ event: "control/request", request_id: requestId }));
  stageRef.value?.focus();
}

function releaseControl() {
  if (dc?.readyState === "open") {
    dc.send(JSON.stringify({ event: "control/release" }));
  }
  controlMode.value = "observe";
}

function handleDataMessage(event: MessageEvent) {
  if (typeof event.data !== "string") return;
  try {
    const msg = JSON.parse(event.data) as { event?: string; text?: string };
    if (msg.event === "control/locked") {
      controlMode.value = "control";
      stageRef.value?.focus();
    } else if (msg.event === "control/release") {
      controlMode.value = "observe";
    } else if (msg.event === "control/clipboard" && typeof msg.text === "string") {
      void navigator.clipboard.writeText(msg.text).catch(() => {});
    }
  } catch {
    // ignore non-json frames
  }
}

async function attachStreamToVideo(stream: MediaStream) {
  remoteStream = stream;
  await nextTick();
  if (videoRef.value) {
    videoRef.value.srcObject = stream;
    await videoRef.value.play().catch(() => {});
  }
}

async function connectCloudBrowser() {
  const seq = ++connectSeq;
  cleanupConnection();
  connState.value = "connecting";
  errorMessage.value = "";

  try {
    const peer = new RTCPeerConnection();
    pc = peer;

    peer.onconnectionstatechange = () => {
      if (seq !== connectSeq) return;
      if (peer.connectionState === "failed" || peer.connectionState === "closed") {
        connState.value = "error";
        errorMessage.value = "云端浏览器 WebRTC 连接已断开，请点击重新连接。";
      }
    };
    peer.oniceconnectionstatechange = () => {
      if (seq !== connectSeq) return;
      if (peer.iceConnectionState === "failed") {
        connState.value = "error";
        errorMessage.value = "网络通道建立失败，请检查代理或点击重新连接。";
      }
    };

    peer.addTransceiver("audio", { direction: "inactive" });
    const videoTx = peer.addTransceiver("video", { direction: "recvonly" });
    const caps = globalThis.RTCRtpReceiver?.getCapabilities?.("video")?.codecs;
    const h265 = caps?.filter((c) => c.mimeType.toLowerCase() === "video/h265");
    if (caps && h265 && h265.length > 0 && typeof videoTx.setCodecPreferences === "function") {
      videoTx.setCodecPreferences([
        ...h265,
        ...caps.filter((c) => c.mimeType.toLowerCase() !== "video/h265"),
      ]);
    }

    const channel = peer.createDataChannel("");
    dc = channel;
    channel.onmessage = (ev) => {
      if (seq === connectSeq) handleDataMessage(ev);
    };
    channel.onopen = () => {
      if (seq === connectSeq && remoteStream) {
        connState.value = "streaming";
      }
    };
    channel.onclose = () => {
      if (seq === connectSeq) controlMode.value = "observe";
    };

    peer.ontrack = (ev) => {
      if (seq !== connectSeq || ev.track.kind !== "video") return;
      const stream = ev.streams[0] ?? new MediaStream([ev.track]);
      connState.value = "streaming";
      void attachStreamToVideo(stream);
    };

    const offer = await peer.createOffer();
    if (seq !== connectSeq) return;
    if (offer.sdp) {
      offer.sdp = offer.sdp.replace(
        /^(a=fmtp:\d+ (?=[^\r\n]*\bprofile-id=1(?:;|\r?$))[^\r\n]*\blevel-id=)(\d+)/gm,
        (_full, prefix: string, level: string) => `${prefix}${Math.min(Number(level), 123)}`,
      );
    }
    await peer.setLocalDescription(offer);
    if (seq !== connectSeq) return;

    const answerSdp = await negotiateDotCloudBrowserSdp(
      props.accountId,
      props.dotId,
      offer.sdp ?? "",
    );
    if (seq !== connectSeq) return;

    await peer.setRemoteDescription({ type: "answer", sdp: answerSdp });
  } catch (error) {
    if (seq !== connectSeq) return;
    connState.value = "error";
    errorMessage.value = String(error);
  }
}

watch(
  () => [props.accountId, props.dotId],
  () => {
    void connectCloudBrowser();
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  connectSeq += 1;
  cleanupConnection();
});
</script>

<template>
  <section
    class="flex min-h-0 flex-col border-l border-[var(--ui-line)] bg-[var(--ui-bg)]"
    :class="
      expanded
        ? 'fixed inset-4 z-50 overflow-hidden rounded-2xl border border-[var(--ui-line-strong)] bg-[#0f1219] shadow-2xl'
        : 'min-w-[460px] flex-[1.2]'
    "
  >
    <!-- Header -->
    <header
      class="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--ui-line)] px-3 py-2"
      :class="expanded ? 'bg-[#141824]' : 'bg-[var(--ui-surface)]'"
    >
      <div class="flex min-w-0 items-center gap-2">
        <Globe :size="15" class="shrink-0 text-[var(--ui-accent)]" />
        <strong class="truncate text-xs font-semibold text-[var(--ui-text)]">
          {{ dotName }} · 云端浏览器
        </strong>
        <span
          v-if="connState === 'streaming'"
          class="rounded-full bg-[var(--ui-success-soft)] px-2 py-0.5 text-[10.5px] text-[var(--ui-success)]"
        >
          {{ controlMode === "control" ? "已接管控制" : "实时画面" }}
        </span>
        <span
          v-else-if="connState === 'connecting'"
          class="inline-flex items-center gap-1 rounded-full bg-[var(--ui-accent-soft)] px-2 py-0.5 text-[10.5px] text-[var(--ui-accent)]"
        >
          <LoaderCircle :size="10.5" class="animate-spin" />
          <span>正在连接</span>
        </span>
        <span
          v-else
          class="rounded-full bg-[var(--ui-danger-soft)] px-2 py-0.5 text-[10.5px] text-[var(--ui-danger)]"
        >
          连接失败
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-1">
        <button
          type="button"
          class="ui-icon-button h-7 w-7"
          title="重新连接云端浏览器"
          @click="connectCloudBrowser"
        >
          <RefreshCw :size="13" :class="{ 'animate-spin': connState === 'connecting' }" />
        </button>
        <button
          type="button"
          class="ui-icon-button h-7 w-7"
          :title="expanded ? '恢复分屏' : '放大全屏'"
          @click="expanded = !expanded"
        >
          <Minimize2 v-if="expanded" :size="13.5" />
          <Maximize2 v-else :size="13.5" />
        </button>
        <button
          type="button"
          class="ui-icon-button h-7 w-7"
          title="关闭云端浏览器"
          @click="emit('close')"
        >
          <X :size="14" />
        </button>
      </div>
    </header>

    <!-- Live WebRTC Video Stage -->
    <div
      ref="stageRef"
      tabindex="0"
      class="relative flex min-h-0 flex-1 flex-col items-center justify-center overflow-hidden bg-[#0c0e14] p-3 outline-none"
      @keydown="handleStageKeyDown"
      @keyup="handleStageKeyUp"
    >
      <div
        v-if="connState === 'connecting'"
        class="flex flex-col items-center gap-2.5 text-xs text-[var(--ui-text-muted)]"
      >
        <LoaderCircle :size="24" class="animate-spin text-[var(--ui-accent)]" />
        <span>正在通过 AT 直连 Dot 云端浏览器（免网页登录）…</span>
      </div>

      <div
        v-else-if="connState === 'error'"
        class="max-w-md rounded-2xl border border-[var(--ui-danger)]/40 bg-[var(--ui-danger-soft)] p-5 text-center text-xs text-[var(--ui-danger)]"
      >
        <p class="leading-relaxed">{{ errorMessage }}</p>
        <BaseButton class="mt-3" variant="secondary" size="sm" @click="connectCloudBrowser">
          <RefreshCw :size="12.5" />
          <span>重新连接</span>
        </BaseButton>
      </div>

      <video
        v-show="connState === 'streaming'"
        ref="videoRef"
        autoplay
        playsinline
        muted
        class="h-full w-full rounded-xl bg-black object-contain transition"
        :class="
          controlMode === 'control'
            ? 'cursor-default ring-2 ring-[var(--ui-accent)]'
            : 'cursor-pointer ring-1 ring-[var(--ui-line)]'
        "
        @mousemove="handleVideoMouseMove"
        @mousedown="handleVideoMouseDown"
        @mouseup="handleVideoMouseUp"
        @wheel="handleVideoWheel"
        @contextmenu.prevent
      />

      <!-- Bottom Floating Control Pill (Take Over / Return Control) -->
      <div
        v-if="connState === 'streaming'"
        class="absolute bottom-5 left-1/2 flex -translate-x-1/2 items-center gap-2.5 rounded-full border px-3.5 py-1.5 text-xs shadow-2xl backdrop-blur-md"
        :class="
          controlMode === 'control'
            ? 'border-[var(--ui-accent)] bg-[var(--ui-solid-accent)] text-[var(--ui-on-accent)]'
            : 'border-[var(--ui-line-strong)] bg-[var(--ui-bg)]/90 text-[var(--ui-text)]'
        "
      >
        <template v-if="controlMode === 'control'">
          <span class="font-medium">你已接管控制</span>
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-full bg-black/20 px-2.5 py-0.5 text-[11px] font-medium transition hover:bg-black/35"
            @click="releaseControl"
          >
            <Undo2 :size="12" />
            <span>归还控制</span>
          </button>
        </template>
        <template v-else>
          <span class="text-[var(--ui-text-secondary)]">正在观看云端浏览器</span>
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-full bg-[var(--ui-solid-accent)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--ui-on-accent)] transition hover:opacity-90"
            :disabled="controlMode === 'requesting'"
            @click="requestControl"
          >
            <Hand :size="12" />
            <span>{{ controlMode === "requesting" ? "接管中…" : "接管控制" }}</span>
          </button>
        </template>
      </div>
    </div>
  </section>
</template>
