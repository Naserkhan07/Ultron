import { useEffect, useRef, useState, type RefObject } from "react";
import { createVisi } from "visi-react";
import { cn } from "@/lib/utils";
import { isCompanion } from "../desktop-window";
import { mountFace, type FaceCanvas } from "./face-canvas";
import { voiceLevel } from "./mouth";

/** The floating face is drawn this much later than its page is there. */
const FIRST_MS = 200;

export type FaceState = "idle" | "wake" | "listen" | "think" | "tool" | "look" | "speak" | "success" | "error" | "ask";

/** Ultron's face (visi-react). It is another character every few seconds and has moves for all that Ultron does. It listens, thinks, speaks with Ultron's voice and shows how things went. */
export function Face({
  state,
  heard,
  lookAt,
  onDrawn,
  className,
}: {
  state: FaceState;
  /** What you have said so far: it nods whenever this grows. */
  heard?: string;
  /** Something on the page to look at, such as a question to you. */
  lookAt?: RefObject<Element | null> | undefined;
  /** Called with the picture after each frame. */
  onDrawn?: (canvas: HTMLCanvasElement) => void;
  className?: string;
}) {
  // Work would gather it into a ball, and then the face is gone.
  const [visi] = useState(() => createVisi({ figure: "visitor", restingMood: "calm", ballWhileWorking: false, followPointer: false }));
  const canvas = useRef<HTMLCanvasElement>(null);
  const drawn = useRef<FaceCanvas | undefined>(undefined);
  const tell = useRef(onDrawn);
  tell.current = onDrawn;
  const latest = useRef({ state, lookAt });
  latest.current = { state, lookAt };
  const [plain, setPlain] = useState(false);

  useEffect(() => {
    const picture = canvas.current!;
    // The first time on a PC the graphics card needs some seconds to get ready,
    // and nothing else happens then. What was said is sent before that.
    const timer = setTimeout(() => {
      try {
        drawn.current = mountFace(picture, visi, () => tell.current?.(picture));
        drawn.current.show(latest.current.state);
        drawn.current.update({ target: latest.current.lookAt ?? null });
      } catch {
        setPlain(true);
      }
    }, isCompanion ? FIRST_MS : 0);
    return () => {
      clearTimeout(timer);
      drawn.current?.destroy();
      drawn.current = undefined;
    };
  }, [visi]);
  useEffect(() => drawn.current?.update({ target: lookAt ?? null }), [lookAt]);

  useEffect(() => drawn.current?.show(state), [state]);

  useEffect(() => {
    switch (state) {
      case "wake":
        visi.listen();
        visi.feel("delighted", { over: 0.3, hold: 1.2 });
        break;
      case "listen":
        visi.listen();
        visi.feel("warm");
        break;
      case "think":
        visi.think();
        visi.feel("curious");
        break;
      case "tool":
        visi.work();
        visi.feel("curious", { settleMotion: true });
        break;
      case "look":
        visi.idle();
        visi.feel("curious");
        break;
      case "ask":
        visi.idle();
        visi.feel("unsure");
        break;
      case "success":
        visi.idle();
        visi.feel("delighted", { hold: 1.8 });
        break;
      case "error":
        visi.idle();
        visi.feel("deflated");
        break;
      case "speak": {
        visi.speak();
        visi.feel("warm");
        let next = 0;
        let gesture = performance.now() + 600;
        const move = () => {
          visi.voice(voiceLevel());
          // One of visi's own small gestures now and then, on top of the hands'.
          if (performance.now() > gesture) {
            visi.accent();
            gesture = performance.now() + 900 + 1600 * Math.random();
          }
          next = requestAnimationFrame(move);
        };
        move();
        return () => {
          cancelAnimationFrame(next);
          visi.voice(null);
        };
      }
      default:
        visi.idle();
        visi.feel(null);
    }
    return undefined;
  }, [state, visi]);

  const before = useRef(0);
  useEffect(() => {
    const length = heard?.length ?? 0;
    if (length > before.current && visi.state.activity === "listening") {
      visi.accent("soft-nod");
      drawn.current?.hear();
    }
    before.current = length;
  }, [heard, visi]);

  // Without WebGL a plain glow still shows that Ultron is there.
  if (plain)
    return (
      <div className={cn("grid aspect-square place-items-center", className)}>
        <div className="size-1/2 animate-pulse rounded-full bg-[radial-gradient(circle,#ff6a4d,#b01018_55%,transparent_72%)]" />
      </div>
    );
  return (
    <div aria-hidden className={cn("aspect-square", className)}>
      <canvas ref={canvas} className="block size-full touch-none" />
    </div>
  );
}
