/** Ultron's voice: sentences are made on this computer and played in order. */

let context: AudioContext | undefined;
let analyser: AnalyserNode | undefined;
const wave = new Float32Array(1024);

/** How loud Ultron is speaking now, 0 to 1. */
export function voiceLevel(): number {
  if (!analyser) return 0;
  analyser.getFloatTimeDomainData(wave);
  return Math.min(1, Math.sqrt(wave.reduce((sum, s) => sum + s * s, 0) / wave.length) * 4);
}

/** Text as it should be spoken, without markdown. */
export const spoken = (text: string) =>
  text
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/https?:\/\/\S+/g, "the link")
    .replace(/^\s*[-|: ]+$/gm, " ")
    .replace(/[*`~]/g, "")
    .replace(/[_#>|]/g, " ")
    .replace(/\s+/g, " ")
    .trim();

async function make(text: string): Promise<AudioBuffer> {
  const reply = await fetch("/api/tts", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ text }),
  });
  if (!reply.ok) throw new Error(`speech failed: ${reply.status}`);
  return context!.decodeAudioData(await reply.arrayBuffer());
}

/** `onChange` is told when speaking starts and when all of it is done. */
export function createMouth(onChange: (speaking: boolean) => void) {
  let turn = 0;
  let left = 0;
  let source: AudioBufferSourceNode | undefined;
  let order: Promise<void> = Promise.resolve();

  return {
    get busy() {
      return left > 0;
    },
    say(text: string) {
      // Short pieces, so the first is heard while the rest are being made.
      const parts: string[] = [];
      for (const sentence of spoken(text).match(/.+?(?:[.!?…।]+(?=\s|$)|.{300}(?=\s)|$)\s*/g) ?? []) {
        const last = parts[parts.length - 1];
        // The very first is heard sooner by itself.
        const alone = parts.length === 1 && left === 0;
        if (last && !alone && last.length + sentence.length < 160) parts[parts.length - 1] = last + sentence;
        else parts.push(sentence);
      }
      const opening = left === 0 && parts[0]?.length > 80 && /^.{20,80}?[,;:](?=\s)/.exec(parts[0]);
      if (opening) parts.splice(0, 1, opening[0], parts[0].slice(opening[0].length));
      parts.forEach((part) => this.play(part));
    },
    play(words: string) {
      if (!/[\p{L}\p{N}]/u.test(words)) return;
      // Sound is prepared further ahead, so a busy computer does not make it falter.
      context ??= new AudioContext({ latencyHint: "playback" });
      if (!analyser) {
        analyser = context.createAnalyser();
        analyser.fftSize = 1024;
        analyser.connect(context.destination);
      }
      void context.resume();
      const mine = turn;
      left++;
      // One sentence is made at a time, always ahead of the one playing.
      const sound = (making = making.then(() => (mine === turn ? make(words.slice(0, 1000)) : undefined)).catch(() => undefined));
      order = order.then(async () => {
        const buffer = await sound;
        if (mine !== turn) return;
        if (buffer) {
          onChange(true);
          await new Promise<void>((done) => {
            source = context!.createBufferSource();
            source.buffer = buffer;
            source.connect(analyser!);
            source.onended = () => done();
            source.start();
          });
        }
        if (mine === turn && --left === 0) onChange(false);
      });
    },
    stop() {
      turn++;
      left = 0;
      source?.stop();
      source = undefined;
    },
  };
}
let making: Promise<AudioBuffer | undefined> = Promise.resolve(undefined);
