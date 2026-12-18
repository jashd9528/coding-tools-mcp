export interface RecordedAudioPayload {
  base64: string;
  mimeType: string;
  durationMs: number;
}

export interface ActiveVoiceSession {
  stop: () => Promise<RecordedAudioPayload>;
  cancel: () => void;
}

function downsampleTo16kPcm(chunks: Float32Array[], inputRate: number): Int16Array {
  let totalLen = 0;
  for (const c of chunks) totalLen += c.length;
  const merged = new Float32Array(totalLen);
  let offset = 0;
  for (const c of chunks) {
    merged.set(c, offset);
    offset += c.length;
  }
  const targetRate = 16000;
  if (inputRate <= targetRate) {
    const pcm = new Int16Array(merged.length);
    for (let i = 0; i < merged.length; i++) {
      const s = Math.max(-1, Math.min(1, merged[i]));
      pcm[i] = s < 0 ? s * 0x8000 : s * 0x7fff;
    }
    return pcm;
  }
  const ratio = inputRate / targetRate;
  const outLen = Math.max(1, Math.floor(merged.length / ratio));
  const pcm = new Int16Array(outLen);
  for (let i = 0; i < outLen; i++) {
    const start = Math.floor(i * ratio);
    const end = Math.min(merged.length, Math.floor((i + 1) * ratio));
    let sum = 0;
    let count = 0;
    for (let j = start; j < end; j++) {
      sum += merged[j];
      count += 1;
    }
    const sample = count > 0 ? sum / count : 0;
    const clamped = Math.max(-1, Math.min(1, sample));
    pcm[i] = clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff;
  }
  return pcm;
}

function encodeWavBytes(pcm: Int16Array, sampleRate: number): Uint8Array {
  const byteLength = 44 + pcm.length * 2;
  const buffer = new ArrayBuffer(byteLength);
  const view = new DataView(buffer);
  const writeStr = (pos: number, str: string) => {
    for (let i = 0; i < str.length; i++) view.setUint8(pos + i, str.charCodeAt(i));
  };
  writeStr(0, "RIFF");
  view.setUint32(4, 36 + pcm.length * 2, true);
  writeStr(8, "WAVE");
  writeStr(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  writeStr(36, "data");
  view.setUint32(40, pcm.length * 2, true);
  let pos = 44;
  for (let i = 0; i < pcm.length; i++, pos += 2) {
    view.setInt16(pos, pcm[i], true);
  }
  return new Uint8Array(buffer);
}

function bytesToBase64(bytes: Uint8Array): string {
  const CHUNK = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += CHUNK) {
    const slice = bytes.subarray(i, i + CHUNK);
    binary += String.fromCharCode(...slice);
  }
  return btoa(binary);
}

/**
 * Captures microphone audio via Web Audio API and encodes a compact 16kHz mono WAV
 * directly compatible with ChatGPT's official `/backend-api/transcribe` Whisper endpoint.
 */
export async function startVoiceRecording(): Promise<ActiveVoiceSession> {
  if (!navigator.mediaDevices?.getUserMedia) {
    throw new Error("当前环境不支持麦克风录音，可使用系统快捷键 Win+H 语音听写");
  }
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      audio: {
        echoCancellation: true,
        noiseSuppression: true,
        autoGainControl: true,
      },
    });
  } catch (err) {
    const msg = String(err);
    if (msg.includes("NotAllowed") || msg.includes("Permission")) {
      throw new Error("未授予麦克风权限，请在 Windows 隐私设置中允许应用访问麦克风");
    }
    if (msg.includes("NotFound")) {
      throw new Error("未检测到可用的麦克风输入设备");
    }
    throw new Error(`启动麦克风失败：${msg}`);
  }

  const audioCtx = new AudioContext();
  const source = audioCtx.createMediaStreamSource(stream);
  const processor = audioCtx.createScriptProcessor(4096, 1, 1);
  const chunks: Float32Array[] = [];
  const startedAt = Date.now();
  let closed = false;

  processor.onaudioprocess = (ev) => {
    if (closed) return;
    const input = ev.inputBuffer.getChannelData(0);
    chunks.push(new Float32Array(input));
  };
  source.connect(processor);
  processor.connect(audioCtx.destination);

  const teardown = () => {
    if (closed) return;
    closed = true;
    try {
      processor.disconnect();
      source.disconnect();
    } catch {
      // ignore disconnect errors
    }
    for (const track of stream.getTracks()) track.stop();
    void audioCtx.close().catch(() => {});
  };

  return {
    cancel: () => {
      chunks.length = 0;
      teardown();
    },
    stop: async () => {
      const durationMs = Math.max(0, Date.now() - startedAt);
      const sampleRate = audioCtx.sampleRate || 48000;
      teardown();
      if (durationMs < 300 || chunks.length === 0) {
        throw new Error("录音时间太短，请按住或说话至少 1 秒再结束");
      }
      const pcm = downsampleTo16kPcm(chunks, sampleRate);
      const wav = encodeWavBytes(pcm, Math.min(sampleRate, 16000));
      return {
        base64: bytesToBase64(wav),
        mimeType: "audio/wav",
        durationMs,
      };
    },
  };
}
