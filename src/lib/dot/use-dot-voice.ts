import { nextTick, ref, watch, type ComputedRef, type Ref } from "vue";
import { transcribeDotAudio } from "$lib/api/dot-accounts";
import { startVoiceRecording, type ActiveVoiceSession } from "$lib/dot/voice-recorder";
import { showToast } from "$lib/stores/toast";

const VOICE_AUTO_SEND_KEY = "dot_voice_auto_send_v1";

export function useDotVoice(options: {
  accountId: () => string;
  activeRoomId: Ref<string>;
  hasAccessToken: ComputedRef<boolean>;
  draftText: Ref<string>;
  textareaRef: Ref<HTMLTextAreaElement | null>;
  onAutoSend: () => Promise<void>;
}) {
  const voiceRecording = ref(false);
  const voiceTranscribing = ref(false);
  const voiceSeconds = ref(0);
  const voiceAutoSend = ref(localStorage.getItem(VOICE_AUTO_SEND_KEY) === "1");
  let altVoiceHoldActive = false;
  let voiceSession: ActiveVoiceSession | null = null;
  let voiceTimer: number | null = null;

  watch(voiceAutoSend, (val) => {
    try {
      localStorage.setItem(VOICE_AUTO_SEND_KEY, val ? "1" : "0");
    } catch {
      // ignore storage errors
    }
  });

  function formatVoiceTimer(sec: number): string {
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }

  function clearVoiceTimer() {
    if (voiceTimer !== null) {
      window.clearInterval(voiceTimer);
      voiceTimer = null;
    }
  }

  async function startVoiceDictation() {
    if (voiceRecording.value || voiceTranscribing.value) return;
    if (!options.hasAccessToken.value) {
      showToast("请先导入 AT 后再使用官方语音转写", { kind: "warning" });
      return;
    }
    try {
      voiceSession = await startVoiceRecording();
      voiceRecording.value = true;
      voiceSeconds.value = 0;
      clearVoiceTimer();
      voiceTimer = window.setInterval(() => {
        voiceSeconds.value += 1;
      }, 1000);
    } catch (error) {
      showToast(String(error), { title: "无法开启语音输入", kind: "error" });
    }
  }

  function cancelVoiceDictation() {
    clearVoiceTimer();
    voiceSession?.cancel();
    voiceSession = null;
    voiceRecording.value = false;
    voiceSeconds.value = 0;
    altVoiceHoldActive = false;
  }

  async function stopAndTranscribeVoice() {
    const session = voiceSession;
    if (!session || voiceTranscribing.value) return;
    clearVoiceTimer();
    voiceSession = null;
    voiceRecording.value = false;
    voiceTranscribing.value = true;
    try {
      const recorded = await session.stop();
      const text = await transcribeDotAudio(
        options.accountId(),
        recorded.base64,
        recorded.mimeType,
      );
      if (!text) {
        showToast("未识别到有效语音内容，请靠近麦克风重试", { kind: "info" });
        return;
      }
      options.draftText.value = options.draftText.value.trim()
        ? `${options.draftText.value.trim()} ${text}`
        : text;
      if (voiceAutoSend.value && options.activeRoomId.value) {
        await nextTick();
        await options.onAutoSend();
      } else {
        options.textareaRef.value?.focus();
      }
    } catch (error) {
      showToast(String(error), { title: "语音转写失败", kind: "error" });
    } finally {
      voiceTranscribing.value = false;
      voiceSeconds.value = 0;
    }
  }

  function handleVoiceHoldKeydown(event: KeyboardEvent): boolean {
    if (
      event.altKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      event.key.toLowerCase() === "v" &&
      !event.repeat &&
      options.hasAccessToken.value &&
      !voiceRecording.value &&
      !voiceTranscribing.value
    ) {
      event.preventDefault();
      altVoiceHoldActive = true;
      void startVoiceDictation();
      return true;
    }
    return false;
  }

  function handleVoiceHoldKeyup(event: KeyboardEvent) {
    if (!altVoiceHoldActive) return;
    if (event.key === "Alt" || event.key.toLowerCase() === "v") {
      altVoiceHoldActive = false;
      if (voiceRecording.value) {
        void stopAndTranscribeVoice();
      }
    }
  }

  return {
    voiceRecording,
    voiceTranscribing,
    voiceSeconds,
    voiceAutoSend,
    formatVoiceTimer,
    startVoiceDictation,
    cancelVoiceDictation,
    stopAndTranscribeVoice,
    handleVoiceHoldKeydown,
    handleVoiceHoldKeyup,
  };
}
