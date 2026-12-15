import type { DictationAdapter, SpeechSynthesisAdapter } from "@assistant-ui/react";
import { toast } from "sonner";
import { microphoneProblem, openEars } from "./voice/ears";

function listeners<A extends unknown[]>() {
  const all = new Set<(...args: A) => void>();
  return {
    add: (f: (...args: A) => void) => (all.add(f), () => void all.delete(f)),
    tell: (...args: A) => all.forEach((f) => f(...args)),
  };
}

/** The microphone, written into the message box while you talk. */
export const dictation: DictationAdapter = {
  disableInputDuringDictation: true,
  listen() {
    const started = listeners<[]>();
    const ended = listeners<[DictationAdapter.Result]>();
    const heard = listeners<[DictationAdapter.Result]>();
    const stopped = (reason: "stopped" | "cancelled" | "error", error?: unknown) => {
      if (session.status.type === "ended") return;
      session.status = { type: "ended", reason, error };
      ended.tell({ transcript: "" });
    };
    const ready = openEars({
      pauseMs: 700,
      onLive: (transcript) => heard.tell({ transcript, isFinal: false }),
      onSentence: (transcript) => transcript && heard.tell({ transcript, isFinal: true }),
      onError: (error) => toast.error(`That could not be written down: ${error.message}`),
      onTaken: () => stopped("cancelled"),
    });
    const session: DictationAdapter.Session = {
      status: { type: "starting" },
      async stop() {
        await (await ready.catch(() => undefined))?.finish();
        stopped("stopped");
      },
      cancel() {
        void ready.then((ears) => ears.close(), () => {});
        stopped("cancelled");
      },
      onSpeechStart: started.add,
      onSpeechEnd: ended.add,
      onSpeech: heard.add,
    };
    ready.then(
      () => {
        if (session.status.type === "ended") return;
        session.status = { type: "running" };
        started.tell();
      },
      (error) => {
        toast.error(microphoneProblem(error));
        stopped("error", error);
      },
    );
    return session;
  },
};

/** Short pieces, so the first one plays while the rest are being made. */
function pieces(text: string): string[] {
  const plain = text
    .replace(/```[\s\S]*?```/g, " (code) ")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*_#`>|]/g, "");
  const found: string[] = [];
  for (const sentence of plain.match(/[^.!?\n]+[.!?]*|\n+/g) ?? []) {
    for (const part of sentence.trim().match(/.{1,400}(\s|$)|.{1,400}/g) ?? []) {
      const last = found[found.length - 1];
      if (last && last.length + part.length < 200) found[found.length - 1] = `${last} ${part}`;
      else found.push(part);
    }
  }
  return found;
}

/** Reads a reply aloud with the local voice. */
export const speech: SpeechSynthesisAdapter = {
  speak(text) {
    const changed = listeners<[]>();
    let audio: HTMLAudioElement | undefined;
    const ended = () => utterance.status.type === "ended";
    const finish = (reason: "finished" | "cancelled" | "error", error?: unknown) => {
      if (ended()) return;
      utterance.status = { type: "ended", reason, error };
      audio?.pause();
      changed.tell();
    };
    const utterance: SpeechSynthesisAdapter.Utterance = {
      status: { type: "starting" },
      cancel: () => finish("cancelled"),
      subscribe: changed.add,
    };
    const load = async (part: string) => {
      const reply = await fetch("/api/tts", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ text: part }),
      });
      if (!reply.ok) throw new Error(`speech failed: ${reply.status}`);
      return URL.createObjectURL(await reply.blob());
    };
    (async () => {
      const parts = pieces(text);
      let next = parts.length ? load(parts[0]!) : undefined;
      for (let i = 0; i < parts.length; i++) {
        const url = await next!;
        next = i + 1 < parts.length ? load(parts[i + 1]!) : undefined;
        next?.catch(() => {});
        if (ended()) return;
        audio = new Audio(url);
        utterance.status = { type: "running" };
        changed.tell();
        await new Promise<void>((done) => {
          audio!.onended = audio!.onpause = () => done();
          audio!.play().catch(() => done());
        });
        URL.revokeObjectURL(url);
        if (ended()) return;
      }
      finish("finished");
    })().catch((error) => finish("error", error));
    return utterance;
  },
};
