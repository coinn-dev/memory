/**
 * Microphone → 16 kHz mono WAV, with a live level for the orb.
 * WAV keeps it simple and is accepted by Gemini everywhere (WebView's MediaRecorder gives WebM).
 */

export const MAX_SECONDS = 360; // ~11 MB of audio: inside Gemini's inline request limit

export interface Recording {
  /** 0..1 loudness, smoothed; read it every frame. */
  level(): number;
  seconds(): number;
  stop(): Promise<Blob>;
  cancel(): void;
}

export async function record(onAutoStop?: () => void): Promise<Recording> {
  if (!navigator.mediaDevices?.getUserMedia) throw new Error('This device has no microphone access here.');
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
  } catch (e: any) {
    throw new Error(e?.name === 'NotAllowedError' ? 'Microphone permission was denied. Allow it in Android settings → Apps → Memory → Permissions.' : 'Could not start the microphone.');
  }

  const ctx = new AudioContext();
  await ctx.resume();
  const src = ctx.createMediaStreamSource(stream);
  // ScriptProcessor is deprecated but works in every WebView without an extra worklet file.
  const proc = ctx.createScriptProcessor(4096, 1, 1);
  const rate = ctx.sampleRate;
  const target = 16000;
  const chunks: Int16Array[] = [];
  let samples = 0;
  let lvl = 0;
  let carry = 0; // fractional read position for resampling across chunks
  let stopped = false;

  proc.onaudioprocess = (e) => {
    if (stopped) return;
    const x = e.inputBuffer.getChannelData(0);
    let sum = 0;
    for (let i = 0; i < x.length; i++) sum += x[i] * x[i];
    const rms = Math.sqrt(sum / x.length);
    lvl = lvl * 0.6 + Math.min(1, rms * 9) * 0.4;

    // Linear resample to 16 kHz.
    const ratio = rate / target;
    const n = Math.ceil((x.length - carry) / ratio); // positions carry, carry+ratio, … that fall inside this chunk
    const out = new Int16Array(Math.max(0, n));
    for (let i = 0; i < out.length; i++) {
      const p = carry + i * ratio;
      const a = Math.floor(p);
      const b = Math.min(a + 1, x.length - 1);
      const v = x[a] + (x[b] - x[a]) * (p - a);
      out[i] = Math.max(-1, Math.min(1, v)) * 0x7fff;
    }
    carry = carry + out.length * ratio - x.length;
    chunks.push(out);
    samples += out.length;
    if (samples / target >= MAX_SECONDS) onAutoStop?.();
  };
  src.connect(proc);
  proc.connect(ctx.destination);

  const close = () => {
    stopped = true;
    proc.disconnect();
    src.disconnect();
    stream.getTracks().forEach((t) => t.stop());
    ctx.close().catch(() => {});
  };

  return {
    level: () => lvl,
    seconds: () => samples / target,
    cancel: close,
    async stop() {
      close();
      return wav(chunks, samples, target);
    },
  };
}

function wav(chunks: Int16Array[], samples: number, rate: number): Blob {
  const head = new DataView(new ArrayBuffer(44));
  const str = (o: number, s: string) => [...s].forEach((c, i) => head.setUint8(o + i, c.charCodeAt(0)));
  str(0, 'RIFF');
  head.setUint32(4, 36 + samples * 2, true);
  str(8, 'WAVE');
  str(12, 'fmt ');
  head.setUint32(16, 16, true);
  head.setUint16(20, 1, true); // PCM
  head.setUint16(22, 1, true); // mono
  head.setUint32(24, rate, true);
  head.setUint32(28, rate * 2, true);
  head.setUint16(32, 2, true);
  head.setUint16(34, 16, true);
  str(36, 'data');
  head.setUint32(40, samples * 2, true);
  return new Blob([head, ...chunks.map((c) => c.buffer as ArrayBuffer)], { type: 'audio/wav' });
}

export function base64(blob: Blob): Promise<string> {
  return new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result).split(',')[1] ?? '');
    r.onerror = () => rej(r.error);
    r.readAsDataURL(blob);
  });
}
