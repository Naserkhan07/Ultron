/**
 * The microphone, turned into words while you are still talking. Sound is cut
 * into sentences at your pauses. The sentence being spoken is read again and
 * again as it grows, which gives the live words; nothing leaves this computer.
 */

const RATE = 16000;
const FRAME = 512;
const FRAME_MS = (FRAME / RATE) * 1000;
/** Sound kept from before speech is noticed, so the first word is whole. */
const LEAD_FRAMES = 12;
const ONSET_FRAMES = 3;
/** The recogniser is meant for short pieces. */
const LONG_MS = 13_000;
const LONGEST_MS = 18_000;

const TAP = `registerProcessor("tap", class extends AudioWorkletProcessor {
  constructor() { super(); this.kept = new Float32Array(${FRAME}); this.at = 0; }
  process(inputs) {
    const sound = inputs[0][0];
    if (sound) for (const s of sound) {
      this.kept[this.at++] = s;
      if (this.at === ${FRAME}) { this.port.postMessage(this.kept.slice()); this.at = 0; }
    }
    return true;
  }
});`;

/** How loud the microphone is now, 0 to 1. The orb reads it every frame. */
export const microphone = { level: 0 };

function wav(frames: Float32Array[]): Blob {
  const count = frames.length * FRAME;
  const view = new DataView(new ArrayBuffer(44 + count * 2));
  const word = (at: number, text: string) => [...text].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  word(0, "RIFF");
  view.setUint32(4, 36 + count * 2, true);
  word(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, RATE, true);
  view.setUint32(28, RATE * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  word(36, "data");
  view.setUint32(40, count * 2, true);
  let at = 44;
  for (const frame of frames)
    for (const s of frame) {
      view.setInt16(at, Math.max(-1, Math.min(1, s)) * 32767, true);
      at += 2;
    }
  return new Blob([view], { type: "audio/wav" });
}

async function read(frames: Float32Array[]): Promise<string> {
  const form = new FormData();
  form.append("file", wav(frames), "speech.wav");
  const reply = await fetch("/api/workspace/transcribe", { method: "POST", body: form });
  const body = await reply.json();
  if (!reply.ok) throw new Error(body.detail);
  // A sound it cannot make out sends the recogniser round in circles.
  const text = String(body.text ?? "").replace(/(\b[\w' ]{2,40}?\b[,. ]+)\1{2,}/gi, "$1").trim();
  return /[\p{L}\p{N}]/u.test(text) ? text : "";
}

export type Ears = {
  /** Read what was said up to now, then close. */
  finish(): Promise<void>;
  close(): void;
};

type Hearing = {
  /** Silence that ends a sentence. */
  pauseMs: number;
  /** Someone began to speak; the words follow. */
  onStart?(): void;
  /** The sentence so far, while it is being spoken. */
  onLive(text: string): void;
  onSentence(text: string): void;
  onError(error: Error): void;
  /** Something else took the microphone. */
  onTaken(): void;
};

let inUse: { close(): void; taken(): void } | undefined;

export async function openEars(hearing: Hearing): Promise<Ears> {
  inUse?.taken();
  inUse?.close();

  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
  });
  const context = new AudioContext({ sampleRate: RATE });
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    stream.getTracks().forEach((t) => t.stop());
    void context.close();
    microphone.level = 0;
    if (inUse === me) inUse = undefined;
  };
  const me = { close, taken: hearing.onTaken };
  inUse = me;

  let lead: Float32Array[] = [];
  let sentence: Float32Array[] | undefined;
  let loud = 0;
  let quiet = 0;
  let floor = 0.004;
  let total = 0;
  let reading = false;
  let readTo = 0;
  /** The newest reading of this sentence and how many frames it covers. */
  let newest: { text: string; frames: number } | undefined;
  let waiting = 0;
  let order: Promise<void> = Promise.resolve();

  const end = () => {
    const said = sentence!;
    const average = total / said.length;
    // Only silence came after the newest reading, so it is already complete.
    const known = newest && quiet >= said.length - newest.frames + 4 ? newest.text : undefined;
    newest = undefined;
    sentence = undefined;
    lead = [];
    loud = quiet = total = readTo = 0;
    waiting++;
    order = order
      .then(() => known ?? read(said))
      .then(
        (text) => {
          waiting--;
          // Steady noise, not speech: from now on count it as silence.
          if (!text) floor = Math.max(floor, Math.min(average, 0.05));
          if (!closed) hearing.onSentence(text);
        },
        (error) => {
          waiting--;
          if (!closed) hearing.onError(error);
        },
      );
  };

  const live = () => {
    // Less than a second gives wild guesses.
    if (reading || !sentence || waiting || sentence.length < 28 || sentence.length - readTo < 10) return;
    const now = sentence;
    reading = true;
    readTo = now.length;
    const frames = now.length;
    read(now.slice())
      .then((text) => {
        if (sentence === now) newest = { text, frames };
        if (text && !closed && sentence === now) hearing.onLive(text);
      })
      .catch(() => {})
      .finally(() => (reading = false));
  };

  const hear = (frame: Float32Array) => {
    if (closed) return;
    const level = Math.sqrt(frame.reduce((sum, s) => sum + s * s, 0) / frame.length);
    microphone.level += (Math.min(1, level * 7) - microphone.level) * 0.4;
    const isLoud = level > Math.max(0.01, floor * 3);
    if (!sentence) {
      floor = floor * 0.98 + Math.min(level, 0.05) * 0.02;
      lead.push(frame);
      if (lead.length > LEAD_FRAMES) lead.shift();
      loud = isLoud ? loud + 1 : 0;
      if (loud < ONSET_FRAMES) return;
      sentence = lead;
      lead = [];
      hearing.onStart?.();
      return;
    }
    sentence.push(frame);
    total += level;
    quiet = isLoud ? 0 : quiet + 1;
    const length = sentence.length * FRAME_MS;
    const silence = quiet * FRAME_MS;
    if (silence > hearing.pauseMs || (length > LONG_MS && silence > 200) || length > LONGEST_MS) end();
    else live();
  };

  try {
    const url = URL.createObjectURL(new Blob([TAP], { type: "text/javascript" }));
    await context.audioWorklet.addModule(url);
    URL.revokeObjectURL(url);
    const tap = new AudioWorkletNode(context, "tap", { channelCount: 1, channelCountMode: "explicit" });
    tap.port.onmessage = (e) => hear(e.data);
    context.createMediaStreamSource(stream).connect(tap);
    await context.resume();
  } catch (error) {
    close();
    throw error;
  }

  return {
    close,
    async finish() {
      // Stop recording first; the words still being read are waited for.
      stream.getTracks().forEach((t) => t.stop());
      if (sentence) end();
      await order;
      close();
    },
  };
}

/** Why the microphone did not open, in words for the user. */
export function microphoneProblem(error: unknown): string {
  const name = error instanceof DOMException ? error.name : "";
  if (name === "NotAllowedError")
    return "Ultron may not use the microphone. Allow it when asked, or in Windows Settings > Privacy & security > Microphone.";
  if (name === "NotFoundError") return "No microphone was found.";
  if (name === "NotReadableError") return "Another app is using the microphone.";
  return error instanceof Error ? error.message : String(error);
}
