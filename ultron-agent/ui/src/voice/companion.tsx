import { useEffect, useRef, useState } from "react";
import { Maximize2Icon, MicIcon, MicOffIcon, SquareIcon } from "lucide-react";
import type { Approval } from "../api";
import { toWindow } from "../desktop-window";
import { cn } from "@/lib/utils";
import { Orb } from "./orb";
import type { OrbState } from "./orb-states";

const pillButton =
  "grid size-5 cursor-pointer place-items-center rounded-full text-white/70 transition-colors hover:bg-white/15 hover:text-white";

/**
 * Voice Mode as a small orb over other apps: the orb, a pill that says what
 * Ultron is doing, and a bubble with the words. Drag it by the orb.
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
}: {
  state: OrbState;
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
}) {
  // The window is only as tall as what it shows, so it covers little.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const element = box.current!;
    const watch = new ResizeObserver(() => toWindow.height(element.offsetHeight));
    watch.observe(element);
    return () => watch.disconnect();
  }, []);

  // The answer stays a while, then makes room for the app underneath.
  const [faded, setFaded] = useState(false);
  useEffect(() => {
    setFaded(false);
    if (busy || !saying) return;
    const timer = setTimeout(() => setFaded(true), 9000);
    return () => clearTimeout(timer);
  }, [busy, saying]);

  // A press turns into a drag once the pointer moves.
  const from = useRef<{ x: number; y: number } | undefined>(undefined);
  const words = problem ?? (hearing || (faded ? "" : saying));

  return (
    <div ref={box} aria-label="Voice Mode" className="dark text-foreground flex w-full flex-col items-center px-3 pb-3 select-none">
      <button
        type="button"
        data-orb
        aria-label={busy ? "Stop Ultron" : microphone === "on" ? "Turn the microphone off" : "Turn the microphone on"}
        title="Click to stop or to turn the microphone on and off. Drag to move."
        onPointerDown={(e) => (from.current = { x: e.clientX, y: e.clientY })}
        onPointerMove={(e) => {
          const start = from.current;
          if (!start || Math.hypot(e.clientX - start.x, e.clientY - start.y) < 5) return;
          from.current = undefined;
          toWindow.drag();
        }}
        onPointerUp={() => {
          if (from.current) onPress();
          from.current = undefined;
        }}
        className="cursor-grab outline-none active:cursor-grabbing"
      >
        <Orb state={state} grains={26000} className="w-36" />
      </button>

      <div className="-mt-5 flex items-center gap-1 rounded-full border border-white/10 bg-black/80 py-1 pr-1.5 pl-3 text-xs text-white shadow-lg">
        <span role="status" className="max-w-56 truncate">
          {label}
          {task ? <span className="text-white/55"> · {task}</span> : null}
        </span>
        <button type="button" onClick={onPress} aria-label={busy ? "Stop" : "Microphone"} className={pillButton}>
          {busy ? <SquareIcon className="size-2.5 fill-current" /> : microphone === "off" ? <MicOffIcon className="size-3" /> : <MicIcon className="size-3" />}
        </button>
        <button type="button" onClick={onClose} aria-label="Back to the Ultron window" title="Back to the Ultron window" className={pillButton}>
          <Maximize2Icon className="size-3" />
        </button>
      </div>

      {approval ? (
        <div role="alert" className="mt-2 w-full rounded-2xl border border-white/10 bg-black/90 p-3 text-left text-[13px] text-white shadow-lg">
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
