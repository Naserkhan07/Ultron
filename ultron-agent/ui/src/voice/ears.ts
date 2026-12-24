/**
 * The microphone, turned into words while you are still talking. Sound is cut
 * into sentences at your pauses. The sentence being spoken is sent on bit by bit
 * and read as it grows, which gives the live words; nothing leaves this computer.
 */

const RATE = 16000;
const FRAME = 512;
const FRAME_MS = (FRAME / RATE) * 1000;
/** Sound kept from before speech is noticed, so the first word is whole. */
const LEAD_FRAMES = 14;
/** Sent on at once, about a third of a second. */
const BIT_FRAMES = 10;
const ONSET_FRAMES = 3;
/** The recogniser is meant for short pieces. */
const LONG_MS = 13_000;
/** Quiet for this long after a whole command: it is carried out at once. */
const WHOLE_MS = 380;
const LONGEST_MS = 18_000;
/** Sound without words for this long is steady noise. */
const NOISE_MS = 2_500;
/** When only others have talked for this long, begin anew. */
const OTHERS_MS = 5_000;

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

/** How loud the microphone is now, 0 to 1. Read while it listens. */
export const microphone = { level: 0 };

/** Frames as 16-bit samples. */
function packed(frames: Float32Array[]): ArrayBuffer {
  const bytes = new DataView(new ArrayBuffer(frames.length * FRAME * 2));
  let at = 0;
  for (const frame of frames)
    for (const s of frame) {
      bytes.setInt16(at, Math.max(-1, Math.min(1, s)) * 32767, true);
      at += 2;
    }
  return bytes.buffer as ArrayBuffer;
}

type Read = {
  text: string;
  /** It is a whole command that can be carried out as it is. */
  whole?: boolean;
  /** If the user's voice is known: whether it was heard. */
  mine?: boolean;
  /** The user has stopped, and somebody else goes on talking. */
  over?: boolean;
};

/** Sends the next bit of a sentence and gives what it says so far. */
async function read(id: string, frames: Float32Array[], end: boolean, pause = false, talking = false): Promise<Read> {
  const reply = await fetch(`/api/workspace/hear/${id}?end=${end}&pause=${pause}&talking=${talking}`, {
    method: "POST",
    headers: { "Content-Type": "application/octet-stream" },
    body: packed(frames),
  });
  const body = await reply.json();
  if (!reply.ok) throw new Error(body.detail);
  // A sound it cannot make out sends the recogniser round in circles.
  const text = String(body.text ?? "").replace(/(\b[\w' ]{2,40}?\b[,. ]+)\1{2,}/gi, "$1").trim();
  return { ...body, text: /[\p{L}\p{N}]/u.test(text) ? text : "" };
}

/** The agent was away for a moment and has forgotten the sentence: all of it again. */
async function again(said: Float32Array[], error: Error): Promise<Read> {
  // fetch gives a TypeError when nobody answers.
  for (let i = 0; error instanceof TypeError && i < 10; i++) {
    await new Promise((resolve) => setTimeout(resolve, 1000));
    try {
      return await read(crypto.randomUUID(), said, true);
    } catch (next) {
      error = next as Error;
    }
  }
  throw error;
}

type Microphone = { mute(): void; close(): void };

/** The microphone, frame by frame. */
async function openMicrophone(onFrame: (frame: Float32Array) => void): Promise<Microphone> {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
  });
  const context = new AudioContext({ sampleRate: RATE });
  const mute = () => stream.getTracks().forEach((t) => t.stop());
  const close = () => {
    mute();
    void context.close();
  };
  try {
    const url = URL.createObjectURL(new Blob([TAP], { type: "text/javascript" }));
    await context.audioWorklet.addModule(url);
    URL.revokeObjectURL(url);
    const tap = new AudioWorkletNode(context, "tap", { channelCount: 1, channelCountMode: "explicit" });
    tap.port.onmessage = (e) => onFrame(e.data);
    context.createMediaStreamSource(stream).connect(tap);
    await context.resume();
  } catch (error) {
    close();
    throw error;
  }
  return { mute, close };
}

/** Records for so many seconds; nothing if it is stopped before. */
export async function record(seconds: number, onLeft: (seconds: number) => void, stop: AbortSignal): Promise<ArrayBuffer | undefined> {
  const frames: Float32Array[] = [];
  let left = seconds;
  let done = () => {};
  const finished = new Promise<void>((resolve) => (done = resolve));
  stop.addEventListener("abort", () => done());
  const opened = await openMicrophone((frame) => {
    if (left <= 0) return;
    frames.push(frame);
    const now = Math.max(0, Math.ceil(seconds - (frames.length * FRAME_MS) / 1000));
    if (now === left) return;
    left = now;
    if (left) onLeft(left);
    else done();
  });
  if (!stop.aborted) await finished;
  opened.close();
  return stop.aborted ? undefined : packed(frames);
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
  /** Somebody else spoke, and it was left out. */
  onOther?(): void;
  /** The sentence so far, while it is being spoken. */
  onLive(text: string): void;
  /** `whole`: a command that needs nothing more. */
  onSentence(text: string, whole: boolean): void;
  onError(error: Error): void;
  /** Whether Ultron speaks now. Then only short sentences are read, at their end. */
  talking?(): boolean;
  /** Something else took the microphone. */
  onTaken(): void;
  /**
   * Only waiting for these words at the start of a sentence. Anything else is
   * dropped after a moment without being read to its end.
   */
  only?: RegExp;
};

/** How long a sentence is listened to for the words it has to begin with. */
const ONLY_MS = 3000;

let inUse: { close(): void; taken(): void } | undefined;

/** Whether nothing in this window listens. */
export const microphoneFree = () => !inUse;

export async function openEars(hearing: Hearing): Promise<Ears> {
  inUse?.taken();
  inUse?.close();

  let opened: Microphone | undefined;
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    opened?.close();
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
  /** Only the user's voice counts. Whether it is mine is known a little later. */
  let filtered = await fetch("/api/workspace/my-voice")
    .then((reply) => reply.json())
    .then((voice) => voice.learned === true)
    .catch(() => false);
  let spoke = false;
  /** Whether this pause was already looked at. */
  let asked = false;
  /** Whether the sentence began with the words waited for. */
  let called = !hearing.only;
  let ignored = false;
  /** The sentence being spoken, for the recogniser, and how much of it was sent. */
  let id = "";
  let sent = 0;
  let sending: Promise<unknown> | undefined;
  let waiting = 0;
  let order: Promise<void> = Promise.resolve();

  /** The sentence is known already. The recogniser forgets it by itself. */
  const drop = () => {
    sentence = undefined;
    sending = undefined;
    lead = [];
    loud = quiet = total = sent = 0;
    asked = false;
  };

  const end = () => {
    if (ignored) {
      ignored = false;
      return drop();
    }
    const said = sentence!;
    const average = total / said.length;
    const [name, from, before] = [id, sent, sending];
    const talking = hearing.talking?.() ?? false;
    sentence = undefined;
    // While others talk the next word may follow at once.
    lead = filtered ? said.slice(-LEAD_FRAMES) : [];
    loud = quiet = total = sent = 0;
    sending = undefined;
    waiting++;
    order = order
      .then(() => before)
      .then(() => read(name, said.slice(from), true, false, talking).catch((error) => again(said, error)))
      .then(
        ({ text, mine, whole = false }) => {
          waiting--;
          if (mine === false) {
            if (!closed) hearing.onOther?.();
            return;
          }
          // Steady noise, not speech: from now on count it as silence.
          // A short word that was not understood is no noise.
          if (!text && !talking && said.length * FRAME_MS > NOISE_MS) floor = Math.max(floor, Math.min(average, 0.05));
          if (!closed) hearing.onSentence(text, whole);
        },
        (error) => {
          waiting--;
          if (!closed) hearing.onError(error);
        },
      );
  };

  const live = () => {
    // One bit at a time, in order. What was said meanwhile goes with the next.
    const pause = !asked && quiet * FRAME_MS >= WHOLE_MS;
    if (ignored || sending || !sentence || (!pause && sentence.length - sent < BIT_FRAMES)) return;
    asked ||= pause;
    const now = sentence;
    const from = sent;
    sent = now.length;
    const mine: Promise<unknown> = read(id, now.slice(from), false, pause, hearing.talking?.())
      .then(({ text, mine: own, over, whole }) => {
        if (closed || sentence !== now) return;
        filtered = own !== undefined;
        if (!called) {
          called = hearing.only!.test(text);
          ignored = !called && now.length * FRAME_MS > ONLY_MS;
          if (!called) return;
        }
        if (own && !spoke) {
          spoke = true;
          hearing.onStart?.();
        }
        // Unless the user went on meanwhile.
        if (whole && quiet * FRAME_MS >= WHOLE_MS) {
          drop();
          hearing.onSentence(text, true);
          return;
        }
        if (text) hearing.onLive(text);
        if (own ? over : filtered && now.length * FRAME_MS > OTHERS_MS) end();
      })
      .catch(() => {})
      .finally(() => {
        if (sending === mine) sending = undefined;
      });
    sending = mine;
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
      id = crypto.randomUUID();
      asked = false;
      called = !hearing.only;
      ignored = false;
      lead = [];
      spoke = false;
      if (!filtered) hearing.onStart?.();
      return;
    }
    sentence.push(frame);
    total += level;
    quiet = isLoud ? 0 : quiet + 1;
    if (isLoud) asked = false;
    const length = sentence.length * FRAME_MS;
    const silence = quiet * FRAME_MS;
    if (silence > hearing.pauseMs || (length > LONG_MS && silence > 200) || length > LONGEST_MS) end();
    else live();
  };

  try {
    opened = await openMicrophone(hear);
    // Closed while it was opening.
    if (closed) opened.close();
  } catch (error) {
    close();
    throw error;
  }

  return {
    close,
    async finish() {
      // Stop recording first; the words still being read are waited for.
      opened?.mute();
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
