import { useEffect, useRef, useState } from "react";
import { ArrowUpIcon, Maximize2Icon, MicIcon, MicOffIcon, PencilIcon, SquareIcon } from "lucide-react";
import type { Approval } from "../api";
import { toWindow } from "../desktop-window";
import { cn } from "@/lib/utils";
import { Face, type FaceState } from "./face";
import { outlineOf, type Box } from "./window-shape";

const pillButton =
  "grid size-5 cursor-pointer place-items-center rounded-full text-white/70 transition-colors hover:bg-white/15 hover:text-white";

/**
 * Voice Mode as a small face over other apps: the face, a pill that says what
 * Ultron is doing, and a bubble with the words. Drag it by the face.
 */
export function Companion({
  state,
  label,
  busy,
  microphone,
  hearing,
  saying,
  task,
  problem,
  approval,
  answerApproval,
  onPress,
  onClose,
  typing,
  onTyping,
  onSend,
}: {
  state: FaceState;
  label: string;
  busy: boolean;
  microphone: "off" | "opening" | "on";
  hearing: string;
  saying: string;
  /** What is being worked on. */
  task: string | undefined;
  problem: string | undefined;
  approval: Approval | undefined;
  answerApproval: (id: string, approved: boolean) => Promise<void>;
  onPress: () => void;
  onClose: () => void;
  /** The box to type in is open. */
  typing: boolean;
  onTyping: (on: boolean) => void;
  onSend: (text: string) => void;
}) {
  // The answer stays a while, then makes room for the app underneath.
  const [faded, setFaded] = useState(false);
  useEffect(() => {
    setFaded(false);
    if (busy || !saying) return;
    const timer = setTimeout(() => setFaded(true), 9000);
    return () => clearTimeout(timer);
  }, [busy, saying]);

  const words = problem ?? (hearing || (faded ? "" : saying));
  // Just the body, unless there is something to read beside it.
  const width = approval || words ? 420 : typing ? 340 : task ? 300 : 224;

  // The window is only as large as what it shows, and cut to the outline of the
  // body and the words, so the app underneath can be seen and clicked around it.
  const box = useRef<HTMLDivElement>(null);
  const body = useRef<Box[] | undefined>(undefined);
  const sent = useRef("");
  const cut = () => {
    const parts = [...box.current!.children].map((part, i): Box[] => {
      if (i === 0 && body.current) return body.current;
      const { left, top, width, height } = part.getBoundingClientRect();
      // Room for its shadow.
      return [[left - 8, top - 4, width + 16, height + 14]];
    });
    const boxes = parts.flat();
    const key = boxes.map((b) => b.map(Math.round).join()).join();
    if (key === sent.current) return;
    sent.current = key;
    toWindow.shape(boxes);
  };
  const outline = useRef<ReturnType<typeof outlineOf> | undefined>(undefined);
  const onDrawn = (canvas: HTMLCanvasElement) => {
    outline.current ??= outlineOf(canvas);
    const seen = outline.current.look();
    if (!seen) return;
    body.current = seen;
    cut();
  };
  useEffect(() => {
    const element = box.current!;
    const fit = () => {
      toWindow.size(width, element.offsetHeight);
      cut();
    };
    const watch = new ResizeObserver(fit);
    watch.observe(element);
    return () => watch.disconnect();
  }, [width]);

  // Typing needs the keyboard, which otherwise stays with the app underneath.
  const [text, setText] = useState("");
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (!typing) return;
    toWindow.keys(true);
    field.current?.focus();
    return () => toWindow.keys(false);
  }, [typing]);
  const send = () => {
    const wish = text.trim();
    if (!wish) return;
    setText("");
    onTyping(false);
    onSend(wish);
  };

  const question = useRef<HTMLDivElement>(null);
  // A press turns into a drag once the pointer moves.
  const from = useRef<{ x: number; y: number } | undefined>(undefined);

  return (
    <div ref={box} aria-label="Voice Mode" className="dark text-foreground flex w-full flex-col items-center px-3 pb-3 select-none">
      <button
        type="button"
        data-face
        aria-label={busy ? "Stop Ultron" : microphone === "on" ? "Turn the microphone off" : "Turn the microphone on"}
        onPointerDown={(e) => (from.current = { x: e.clientX, y: e.clientY })}
        onPointerMove={(e) => {
          const start = from.current;
          if (!start || Math.hypot(e.clientX - start.x, e.clientY - start.y) < 5) return;
          from.current = undefined;
          toWindow.drag(start.x, start.y);
        }}
        onPointerUp={() => {
          if (from.current) onPress();
          from.current = undefined;
        }}
        className="cursor-grab outline-none active:cursor-grabbing"
      >
        <Face state={state} heard={hearing} lookAt={approval ? question : undefined} onDrawn={onDrawn} className="w-44" />
      </button>

      <div className="-mt-2 flex items-center gap-1 rounded-full border border-white/10 bg-black/80 py-1 pr-1.5 pl-3 text-xs text-white shadow-lg">
        <span role="status" className="max-w-56 truncate">
          {label}
          {task ? <span className="text-white/55"> · {task}</span> : null}
        </span>
        <button type="button" onClick={onPress} aria-label={busy ? "Stop" : "Microphone"} className={pillButton}>
          {busy ? <SquareIcon className="size-2.5 fill-current" /> : microphone === "off" ? <MicOffIcon className="size-3" /> : <MicIcon className="size-3" />}
        </button>
        <button
          type="button"
          onClick={() => onTyping(!typing)}
          aria-label="Type a task"
          title="Type a task"
          aria-expanded={typing}
          className={cn(pillButton, typing && "bg-white/20 text-white")}
        >
          <PencilIcon className="size-3" />
        </button>
        <button type="button" onClick={onClose} aria-label="Back to the Ultron window" title="Back to the Ultron window" className={pillButton}>
          <Maximize2Icon className="size-3" />
        </button>
      </div>

      {typing ? (
        <div className="mt-2 flex w-full max-w-80 items-end gap-1.5 rounded-2xl border border-white/15 bg-black/90 py-1.5 pr-1.5 pl-3 shadow-lg focus-within:border-white/35">
          <textarea
            ref={field}
            value={text}
            rows={1}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Escape") onTyping(false);
              else if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                send();
              }
            }}
            aria-label="Task for Ultron"
            placeholder="What should Ultron do?"
            className="field-sizing-content max-h-28 min-w-0 flex-1 resize-none bg-transparent py-1 text-sm leading-snug text-white outline-none select-text placeholder:text-white/45"
          />
          <button
            type="button"
            onClick={send}
            disabled={!text.trim()}
            aria-label="Send"
            className="grid size-7 shrink-0 cursor-pointer place-items-center rounded-full bg-white text-black transition-opacity disabled:cursor-default disabled:opacity-30"
          >
            <ArrowUpIcon className="size-4" />
          </button>
        </div>
      ) : null}

      {approval ? (
        <div ref={question} role="alert" className="mt-2 w-full rounded-2xl border border-white/10 bg-black/90 p-3 text-left text-[13px] text-white shadow-lg">
          <p className="text-white/70">{approval.findings_summary}</p>
          <pre className="mt-1.5 max-h-24 overflow-auto font-mono text-xs whitespace-pre-wrap">{approval.exact_target}</pre>
          <div className="mt-2.5 flex gap-2">
            <button type="button" onClick={() => void answerApproval(approval.request_id, true)} className="cursor-pointer rounded-full bg-white px-3.5 py-1 font-medium text-black">
              Allow
            </button>
            <button type="button" onClick={() => void answerApproval(approval.request_id, false)} className="cursor-pointer rounded-full bg-white/15 px-3.5 py-1">
              Deny
            </button>
          </div>
        </div>
      ) : words ? (
        <p
          aria-live="polite"
          className={cn(
            "animate-in fade-in mt-2 line-clamp-5 max-w-full rounded-2xl border border-white/10 bg-black/85 px-3.5 py-2 text-center text-sm leading-snug text-white shadow-lg",
            problem && "text-red-300",
            hearing && !problem && "text-white/80 italic",
          )}
        >
          {words}
        </p>
      ) : null}
    </div>
  );
}
