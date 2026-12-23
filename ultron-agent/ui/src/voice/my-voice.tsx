import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { microphoneProblem, record } from "./ears";

const SECONDS = 14;
const TEXT =
  "Hey Ultron, this is my voice. Open the calculator, then close it again. Every morning I check my messages, plan my day and get to work. Please listen only to me, and to nobody else in the room.";

type Voice = { installed: boolean; learned: boolean };

async function ask(method: string, body?: ArrayBuffer): Promise<Voice> {
  const reply = await fetch("/api/workspace/my-voice", {
    method,
    headers: { "Content-Type": "application/octet-stream" },
    ...(body ? { body } : {}),
  });
  const said = await reply.json();
  if (!reply.ok) throw new Error(said.detail);
  return said;
}

/** Teaches Ultron the user's voice, so that it listens to nobody else. */
export function MyVoice({ onStart, onDone }: { onStart(): void; onDone(): void }) {
  const [voice, setVoice] = useState<Voice>();
  const [left, setLeft] = useState<number>();
  const [problem, setProblem] = useState<string>();
  const mounted = useRef(true);
  const stop = useRef<AbortController | undefined>(undefined);

  useEffect(() => {
    mounted.current = true;
    ask("GET").then(setVoice, () => {});
    return () => {
      mounted.current = false;
      stop.current?.abort();
    };
  }, []);

  if (!voice?.installed) return null;

  const learn = async () => {
    const mine = (stop.current = new AbortController());
    onStart();
    setProblem(undefined);
    setLeft(SECONDS);
    try {
      const sound = await record(SECONDS, setLeft, mine.signal);
      if (sound) {
        setLeft(0);
        setVoice(await ask("POST", sound));
      }
    } catch (error) {
      setProblem(microphoneProblem(error));
    }
    if (stop.current !== mine) return;
    setLeft(undefined);
    if (mounted.current) onDone();
  };

  if (left !== undefined)
    return (
      <div role="dialog" aria-label="Teach Ultron your voice" className="border-foreground/15 bg-card w-full max-w-md rounded-xl border p-4 text-center">
        <p className="text-muted-foreground text-xs">{left ? "Read this aloud, as you normally talk:" : "Learning your voice…"}</p>
        <p className="mt-2 text-base leading-relaxed text-balance">{TEXT}</p>
        <div className="mt-3 flex items-center justify-center gap-3 text-sm">
          <span role="timer">{left ? `${left} s` : ""}</span>
          <Button size="sm" variant="outline" disabled={!left} onClick={() => stop.current?.abort()}>
            Cancel
          </Button>
        </div>
      </div>
    );

  return (
    <div className="flex flex-col items-center gap-1 text-xs">
      {voice.learned ? (
        <div className="text-muted-foreground flex items-center gap-1">
          <span>Listening only to your voice</span>
          <Button size="sm" variant="ghost" className="h-6 px-2 text-xs" onClick={() => void learn()}>
            Learn again
          </Button>
          <Button
            size="sm"
            variant="ghost"
            className="h-6 px-2 text-xs"
            onClick={() => void ask("DELETE").then(setVoice, (e: Error) => setProblem(e.message))}
          >
            Turn off
          </Button>
        </div>
      ) : (
        <Button size="sm" variant="outline" onClick={() => void learn()}>
          Listen only to my voice
        </Button>
      )}
      {problem ? <p role="alert" className="text-destructive max-w-md text-center">{problem}</p> : null}
    </div>
  );
}
