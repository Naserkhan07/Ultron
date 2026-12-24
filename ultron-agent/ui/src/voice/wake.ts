import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { microphoneFree, microphoneProblem, openEars, type Ears } from "./ears";

/** "Hey Ultron" near the start of a sentence, or a sentence that begins with its name. */
const CALL = /^(?:[^\s]+\s+){0,3}?(?:hey|hi|hay|hello|okay|ok|he|are|arre|suno)[\s,.!]+ultron\b[\s,.!?]*|^ultron\b[\s,.!?]*/i;

const KEY = "ultron-wake";
const CALLED = "ultron-called";
const CHANGED = "ultron:wake-changed";
/** Looks this often whether the microphone is free again. */
const RETRY_MS = 3000;

export const wakeWordOn = () => localStorage.getItem(KEY) === "on";

export function setWakeWord(on: boolean) {
  localStorage.setItem(KEY, on ? "on" : "off");
  window.dispatchEvent(new Event(CHANGED));
}

/** The page that opens on a call gets the rest of the sentence this way. */
export function takeCall(): { text: string } | undefined {
  const saved = localStorage.getItem(CALLED);
  localStorage.removeItem(CALLED);
  if (!saved) return undefined;
  const { text, at } = JSON.parse(saved) as { text: string; at: number };
  return Date.now() - at < 10_000 ? { text } : undefined;
}

/**
 * Waits for "Hey Ultron" while nothing else in this window listens. After a
 * call it is quiet until `listen` is called or the microphone is free.
 */
export function useWakeWord(onCall: () => void) {
  const [on, setOn] = useState(false);
  const ears = useRef<Ears | undefined>(undefined);
  const opening = useRef(false);
  /** The companion, in a window of its own, is listening now. */
  const away = useRef(false);
  const call = useRef(onCall);
  call.current = onCall;

  const stop = useCallback(() => {
    ears.current?.close();
    ears.current = undefined;
    setOn(false);
  }, []);

  const start = useCallback(async () => {
    if (!wakeWordOn() || away.current || opening.current || ears.current || !microphoneFree()) return;
    opening.current = true;
    try {
      const opened = await openEars({
        pauseMs: 600,
        only: CALL,
        onLive: () => {},
        onSentence: (text) => {
          if (!CALL.test(text)) return;
          localStorage.setItem(CALLED, JSON.stringify({ text: text.replace(CALL, "").trim(), at: Date.now() }));
          away.current = true;
          stop();
          call.current();
        },
        onError: () => {},
        onTaken: () => {
          ears.current = undefined;
          setOn(false);
        },
      });
      if (!wakeWordOn()) return opened.close();
      ears.current = opened;
      setOn(true);
    } catch (error) {
      // Not again and again: the user has to allow it first.
      if (error instanceof DOMException && error.name === "NotAllowedError") {
        setWakeWord(false);
        toast.error(microphoneProblem(error));
      }
    } finally {
      opening.current = false;
    }
  }, [stop]);

  useEffect(() => {
    if (new URLSearchParams(location.search).has("companion")) return;
    const changed = () => (wakeWordOn() ? void start() : stop());
    changed();
    window.addEventListener(CHANGED, changed);
    const timer = setInterval(() => void start(), RETRY_MS);
    return () => {
      window.removeEventListener(CHANGED, changed);
      clearInterval(timer);
      stop();
    };
  }, [start, stop]);

  const listen = useCallback(() => {
    away.current = false;
    void start();
  }, [start]);
  /** The companion was opened by hand: leave the microphone to it. */
  const leave = useCallback(() => {
    away.current = true;
    stop();
  }, [stop]);
  return { on, listen, leave };
}
