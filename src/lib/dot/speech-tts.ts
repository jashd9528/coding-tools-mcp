import { ref } from "vue";

export const speakingMessageId = ref<string | null>(null);
export const speechRate = ref<number>(1.05);

function cleanTextForSpeech(raw: string): string {
  return raw
    .replace(/```[\s\S]*?```/g, " 代码片段略 ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/!\[[^\]]*\]\([^)]+\)/g, "")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/^\s*#{1,6}\s+/gm, "")
    .replace(/[*_~>]/g, "")
    .replace(/https?:\/\/\S+/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

function detectSpeechLang(text: string): "zh-CN" | "en-US" {
  const zhCount = (text.match(/[\u4e00-\u9fff]/g) ?? []).length;
  const enCount = (text.match(/[a-zA-Z]/g) ?? []).length;
  return enCount > zhCount * 2 ? "en-US" : "zh-CN";
}

export function stopSpeaking() {
  if (typeof window !== "undefined" && "speechSynthesis" in window) {
    window.speechSynthesis.cancel();
  }
  speakingMessageId.value = null;
}

export function toggleSpeakMessage(messageId: string, rawText: string): boolean {
  if (typeof window === "undefined" || !("speechSynthesis" in window)) {
    return false;
  }
  if (speakingMessageId.value === messageId) {
    stopSpeaking();
    return true;
  }
  stopSpeaking();
  const clean = cleanTextForSpeech(rawText);
  if (!clean) return false;

  const utterance = new SpeechSynthesisUtterance(clean);
  const targetLang = detectSpeechLang(clean);
  utterance.lang = targetLang;
  utterance.rate = speechRate.value;

  const voices = window.speechSynthesis.getVoices();
  const preferred =
    voices.find(
      (v) =>
        v.lang.toLowerCase().startsWith(targetLang.toLowerCase()) &&
        /natural|xiaoxiao|yunxi|aria|jenny|neural/i.test(v.name),
    ) ?? voices.find((v) => v.lang.toLowerCase().startsWith(targetLang.slice(0, 2).toLowerCase()));
  if (preferred) utterance.voice = preferred;

  speakingMessageId.value = messageId;
  utterance.onend = () => {
    if (speakingMessageId.value === messageId) speakingMessageId.value = null;
  };
  utterance.onerror = () => {
    if (speakingMessageId.value === messageId) speakingMessageId.value = null;
  };
  window.speechSynthesis.speak(utterance);
  return true;
}
