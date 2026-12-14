// Voice for the console: recordings are turned into WAV, which the app can
// read, and replies get a "Read aloud" button.
const host = window.QwenPaw;
const React = host.host.React;

async function toWav(blob) {
  const context = new AudioContext();
  const sound = await context.decodeAudioData(await blob.arrayBuffer());
  context.close();
  const rate = 16000;
  const offline = new OfflineAudioContext(1, Math.max(1, Math.ceil(sound.duration * rate)), rate);
  const source = offline.createBufferSource();
  source.buffer = sound;
  source.connect(offline.destination);
  source.start();
  const samples = (await offline.startRendering()).getChannelData(0);
  const view = new DataView(new ArrayBuffer(44 + samples.length * 2));
  const word = (at, text) => [...text].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  word(0, "RIFF");
  view.setUint32(4, 36 + samples.length * 2, true);
  word(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  word(36, "data");
  view.setUint32(40, samples.length * 2, true);
  samples.forEach((s, i) => view.setInt16(44 + i * 2, Math.max(-1, Math.min(1, s)) * 32767, true));
  return new Blob([view], { type: "audio/wav" });
}

const send = window.fetch.bind(window);
window.fetch = async (input, options) => {
  const address = String(input?.url ?? input);
  const file = options?.body instanceof FormData ? options.body.get("file") : null;
  if (file && address.endsWith("/workspace/transcribe")) {
    const form = new FormData();
    form.append("file", await toWav(file), "speech.wav");
    return send(input, { ...options, body: form });
  }
  return send(input, options);
};

// The text of a reply, without code blocks and formatting marks.
function words(reply) {
  return (reply?.output ?? [])
    .filter((m) => m.type === "message")
    .flatMap((m) => m.content ?? [])
    .filter((c) => c.type === "text")
    .map((c) => c.text)
    .join("\n")
    .replace(/```[\s\S]*?```/g, " (code) ")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*_#`>|]/g, "")
    .trim();
}

// Short pieces, so the first one plays while the rest are being made.
function pieces(text) {
  const found = [];
  for (const sentence of text.match(/[^.!?\n]+[.!?]*|\n+/g) ?? []) {
    for (const part of sentence.trim().match(/.{1,400}(\s|$)|.{1,400}/g) ?? []) {
      const last = found[found.length - 1];
      if (last && last.length + part.length < 200) found[found.length - 1] = `${last} ${part}`;
      else found.push(part);
    }
  }
  return found;
}

let playing = null;

function stop() {
  playing?.audio?.pause();
  playing = null;
}

async function fetchAudio(text) {
  const reply = await send("/api/tts", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ text }),
  });
  if (!reply.ok) throw new Error(`speech failed: ${reply.status}`);
  return URL.createObjectURL(await reply.blob());
}

async function readAloud(text) {
  const same = playing?.text === text;
  stop();
  // Pressing the button again stops it.
  if (same) return;
  const mine = { text };
  playing = mine;
  const parts = pieces(text);
  let next = parts.length ? fetchAudio(parts[0]) : null;
  for (let i = 0; i < parts.length && playing === mine; i++) {
    const url = await next;
    next = i + 1 < parts.length ? fetchAudio(parts[i + 1]) : null;
    if (playing !== mine) return;
    mine.audio = new Audio(url);
    await new Promise((done) => {
      mine.audio.onended = mine.audio.onpause = done;
      mine.audio.play().catch(done);
    });
    URL.revokeObjectURL(url);
  }
  if (playing === mine) playing = null;
}

host.chat.actions.add("ultron-speech", {
  id: "ultron-read-aloud",
  icon: React.createElement("span", { title: "Read aloud", "aria-label": "Read aloud" }, "\u{1F50A}"),
  onClick: ({ data }) => {
    readAloud(words(data)).catch((error) => console.error(error));
  },
});
