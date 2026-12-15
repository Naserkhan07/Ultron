import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { microphone } from "./ears";
import { voiceLevel } from "./mouth";
import { NeuralOrb } from "./neural-orb";
import { OrbParams, type OrbState } from "./orb-states";

const RED = "#ff2a1f";

/** Open Ultron's neural orb. It moves with your voice and with Ultron's. */
export function Orb({ state, grains, className }: { state: OrbState; grains?: number; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const now = useRef(state);
  now.current = state;
  const [plain, setPlain] = useState(false);

  useEffect(() => {
    const box = canvas.current!;
    const orb = NeuralOrb.create(box, grains);
    if (!orb) return setPlain(true);
    const params = new OrbParams();
    let shown: OrbState | undefined;
    let since = 0;
    let woke = -Infinity;
    let done = -Infinity;
    let last = 0;
    let level = 0;
    let next = 0;
    const draw = (t: number) => {
      next = requestAnimationFrame(draw);
      const size = Math.round(box.clientWidth * Math.min(window.devicePixelRatio || 1, 1.5));
      if (box.width !== size) box.width = box.height = size;
      const current = now.current;
      if (current !== shown) {
        shown = current;
        since = t;
        if (current === "wake") woke = t;
        if (current === "success") done = t;
      }
      const target = current === "speak" ? voiceLevel() : current === "listen" ? microphone.level : 0;
      level += (target - level) * 0.25;
      const dt = last ? (t - last) / 1000 : 0;
      last = t;
      orb.render({
        t: t / 1000,
        dt,
        params: params.step(current, dt),
        stateAge: (t - since) / 1000,
        amp: current === "speak" ? level : 0,
        listen: current === "listen" ? level : 0,
        sinceWake: (t - woke) / 1000,
        sinceDone: (t - done) / 1000,
        accent: RED,
      });
    };
    next = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(next);
      orb.dispose();
      // The canvas goes away with this component, so give its context back.
      box.getContext("webgl2")?.getExtension("WEBGL_lose_context")?.loseContext();
    };
  }, [grains]);

  // Without WebGL2 a plain glow still shows that Ultron is listening.
  if (plain)
    return (
      <div className={cn("grid aspect-square place-items-center", className)}>
        <div className="size-1/2 animate-pulse rounded-full bg-[radial-gradient(circle,#ff6a4d,#b01018_55%,transparent_72%)]" />
      </div>
    );
  return <canvas ref={canvas} aria-hidden className={cn("aspect-square [mask-image:radial-gradient(circle,#000_55%,transparent_70%)]", className)} />;
}
