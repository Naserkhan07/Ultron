import {
  beat, beside, both, burst, chance, chest, clamp01, during, ear, ease, front, grip, hand, line, pointing, popped, put, RAINBOW, shut, stars,
  stream, wave, type Move,
} from "./face-pose";
import { confetti } from "./moves-games";

// What Ultron does while it works for you, with the things it needs for that.

export const WORK = {
  // Listening to you: a hand is always at an ear.
  earTrumpet: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const [x, y] = [b.wide + 0.015, 0.0];
      hand(p, near, x + 0.075, y + 0.01, 0.3, grip);
      line(p, x, y, x + 0.12, y + 0.055, 0.012, "#ffcf4a", { way, as: "metal", b: "#9a6410", in: "over" });
      put(p, "cone", x + 0.17, y + 0.08, 0.075, 0.05, "#ffd95e", { way, k: 0.22, turn: 116, as: "metal", b: "#a86a10", in: "over" });
      put(p, "oval", x + 0.212, y + 0.1, 0.017, 0.07, "#8a5a10", { way, turn: 26, in: "over", as: "flat" });
      stream(t, 3, 1.3, (_i, u, size) => put(p, "arc", x + 0.33 - 0.11 * u, y + 0.155 - 0.05 * u, 0.07 - 0.03 * u, 0.0055, "#7ad8ff", { way, k: 0.75, turn: 116, as: "flat", solid: size, in: "over" }));
      p.turn = -0.14 * way;
      p.roll = 0.13 * way + 0.02 * wave(t, 0.4);
      p.lean = 0.05 * way;
      p.nod = 0.1 * (beat(t, 1.8, 0.45) + beat(t, 3.4, 0.45));
      p.eyes = 1.08;
    },
  },
  soundWaves: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      ear(p, b, near, t);
      stream(t, 4, 1.6, (i, u, size) => put(p, "arc", b.wide + 0.36 - 0.16 * u, 0.02, 0.13 - 0.06 * u, 0.007, ["#38b6ff", "#7ad8ff", "#a06bff", "#ff7ae0"][i % 4]!, { way, k: 0.6, turn: 90, as: "glow", b: "#ffffff", solid: size, in: "behind" }));
      for (let i = 0; i < 7; i++) {
        const high = 0.012 + 0.05 * Math.abs(wave(t, 1.3, i * 0.17)) * Math.abs(wave(t, 0.37, i * 0.09));
        put(p, "box", -(b.wide + 0.08 + 0.032 * i), 0, 0.009, high, RAINBOW[i % 6]!, { way, k: 1, as: "glow", b: "#ffffff", in: "behind" });
      }
      p.turn = -0.12 * way;
      p.roll = 0.09 * way;
      p.nod = 0.1 * (beat(t, 1.5, 0.45) + beat(t, 3.2, 0.45));
      p.eyes = 1.06;
    },
  },
  tinCan: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const [x, y] = [b.wide + 0.03, -0.005];
      hand(p, near, x + 0.05, y - 0.025, 0.35, grip);
      put(p, "box", x + 0.02, y + 0.01, 0.034, 0.045, "#c8d4e2", { way, k: 0.15, turn: 76, as: "metal", b: "#5a6a80", in: "over" });
      put(p, "box", x + 0.02, y + 0.01, 0.034, 0.024, "#ff5a5f", { way, k: 0.05, turn: 76, in: "over" });
      put(p, "wave", (x + 0.61) / 2 + 0.03, y + 0.055, 0.56 - (x + 0.61) / 2 + 0.03, 0.012 + 0.008 * Math.abs(wave(t, 0.7)), "#ffffff", { way, k: 6, turn: 14, as: "flat", in: "over" });
      stream(t, 3, 1.2, (i, u, size) => put(p, i % 2 ? "sparkle" : "note", 0.52 - (0.44 - x) * u, y + 0.16 - 0.05 * u, 0.022 * size, 0.03 * size, RAINBOW[i % 6]!, { way, as: "flat", in: "over" }));
      p.roll = 0.13 * way;
      p.lean = 0.06 * way;
      p.turn = -0.1 * way;
      p.lookX = -0.3 * way;
      p.lookY = 0.4;
      p.nod = 0.1 * (beat(t, 1.4, 0.45) + beat(t, 3.6, 0.45));
      p.eyes = 1.06;
    },
  },

  // Thinking about the answer.
  lightBulb: {
    lasts: 3.8,
    play: (p, t, b, near, _far, way) => {
      const lit = t > 1.7;
      const flicker = lit ? 1 : during(t, 1.1, 1.2) || during(t, 1.4, 1.5) ? 0.7 : 0;
      p.size = 0.86;
      const y = b.half + 0.13 + 0.008 * wave(t, 0.6) + 0.025 * beat(t, 1.7, 0.35);
      if (flicker) put(p, "oval", 0, y, 0.27 * flicker, 0.27 * flicker, "#ffb52e", { as: "aura", b: "#fff6c8", in: "back" });
      if (lit) for (let i = 0; i < 9; i++) {
        const a = ((i - 4) * Math.PI) / 5.6;
        const r = 0.1 + 0.01 * wave(t, 1.6, i / 9);
        put(p, "box", r * Math.sin(a), y + 0.015 + r * Math.cos(a), 0.0055, 0.018, "#ffe14d", { k: 1, turn: (-a * 180) / Math.PI, as: "flat", in: "over" });
      }
      put(p, "oval", 0, y + 0.012, 0.054, 0.056, flicker ? "#ffe14d" : "#aebccc", { b: flicker ? "#ffb52e" : "#6a788c", in: "over" });
      put(p, "box", 0, y - 0.045, 0.026, 0.022, flicker ? "#ffd84d" : "#9aa8ba", { k: 0.3, in: "over" });
      for (const n of [0, 1]) put(p, "box", 0, y - 0.064 - 0.013 * n, 0.024 - 0.005 * n, 0.0055, "#5a6474", { k: 1, in: "over" });
      put(p, "wave", 0, y + 0.01, 0.019, 0.013, flicker ? "#ffffff" : "#6a788c", { k: 3, as: "flat", in: "over" });
      if (!lit) hand(p, near, 0.035, -b.half - 0.005, 0.6, { ...front, curl: 0.8, point: 0.7 });
      else hand(p, near, b.wide + 0.12, 0.06, 0, pointing);
      p.lookY = lit ? 1.1 : 0.6;
      p.lookX = lit ? 0 : 0.7 * wave(t, 0.5);
      p.eyes = lit ? 1.22 : 1;
      p.y = lit ? 0.035 * beat(t, 1.7, 0.4) - 0.01 : 0;
      p.roll = lit ? 0 : 0.09 * way;
      stars(p, t, 1.75, 0, y, 8, 0.2);
    },
  },
  thoughtCloud: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const n = Math.floor(t / 1.15);
      const u = (t % 1.15) / 1.15;
      const [x, y] = [0.29, 0.25 + 0.008 * wave(t, 0.5)];
      put(p, "oval", 0.17, 0.12, 0.017, 0.015, "#ffffff", { way, b: "#c8d6ea", in: "over" });
      put(p, "oval", 0.205, 0.158, 0.025, 0.021, "#ffffff", { way, b: "#c8d6ea", in: "over" });
      put(p, "cloud", x, y, 0.165, 0.105, "#ffffff", { b: "#c8d6ea", way, in: "over" });
      const size = 0.05 * popped(clamp01(u * 5)) * clamp01((1 - u) * 7);
      const tip = 10 * wave(t, 0.9);
      const at = { way, in: "over", turn: tip } as const;
      const shows = n % 4;
      if (shows === 0) put(p, "ask", x, y - 0.002, size, 1.2 * size, "#7a5aff", { ...at, as: "flat" });
      else if (shows === 1) {
        put(p, "flower", x - 0.018, y, 0.9 * size, 0.9 * size, "#ff8a2a", { way, in: "over", k: 8.5, turn: 90 * t });
        put(p, "oval", x - 0.018, y, 0.32 * size, 0.32 * size, "#ffffff", { way, in: "over", as: "flat" });
        put(p, "flower", x + 0.042, y - 0.026, 0.55 * size, 0.55 * size, "#38b6ff", { way, in: "over", k: 7.5, turn: -125 * t });
      } else if (shows === 2) for (const i of [0, 1, 2]) put(p, "box", x + way * (0.036 * i - 0.036), y - 0.036 + (0.35 + 0.3 * i) * size, 0.26 * size, (0.35 + 0.3 * i) * size, RAINBOW[2 * i]!, { way, in: "over", k: 0.3 });
      else put(p, "star", x, y, size, size, "#ffcf2e", { ...at, k: 0.45 });
      hand(p, near, 0.035, -b.half - 0.005 + 0.004 * wave(t, 0.6), 0.6, { ...front, curl: 0.8, point: 0.7 });
      p.lookX = 0.8 * way;
      p.lookY = 0.9;
      p.roll = -0.07 * way;
      p.turn = 0.12 * way;
    },
  },
  scales: {
    lasts: 4.8,
    play: (p, t, b, near, far, way) => {
      const tip = 0.055 * wave(t, 0.5) * (1 - ease(t, 3.2, 3.8)) - 0.055 * ease(t, 3.2, 3.8);
      for (const [side, s] of [[near, 1], [far, -1]] as const) {
        const own = s * way;
        hand(p, side, beside(b) - 0.02, -0.17 + s * tip, -0.95, { ...front, curl: 0.05 });
        const [x, y] = [own * (beside(b) + 0.01), -0.085 + s * tip];
        const chosen = t > 3.6 && s < 0;
        if (chosen) put(p, "oval", x, y, 0.17, 0.17, "#ffd84d", { as: "aura", b: "#ffffff", in: "over" });
        if (s > 0) {
          put(p, "gem", x, y, 0.052, 0.056, "#38b6ff", { k: 6, in: "over", b: "#1a5ac0" });
          put(p, "gem", x, y, 0.028, 0.03, "#bfe8ff", { k: 6, in: "over", as: "flat", solid: 0.6 });
        } else {
          put(p, "star", x, y, 0.06, 0.06, "#ff8a2a", { k: 0.5, in: "over", b: "#c84a08" });
          put(p, "star", x, y, 0.03, 0.03, "#ffe4a8", { k: 0.5, in: "over", as: "flat", solid: 0.7 });
        }
      }
      const looks = t > 3.4 ? -1 : wave(t, 0.5) > 0 ? 1 : -1;
      p.lookX = 0.9 * looks * way;
      p.lookY = -0.4;
      p.turn = 0.2 * looks * way;
      p.lean = 18 * tip * 0.05 * -way;
      p.nod = 0.13 * beat(t, 3.7, 0.5);
      p.eyes = t > 3.4 ? 1.12 : 1;
    },
  },
  connectDots: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const dots: [number, number][] = [[0.24, 0.0], [0.33, 0.14], [0.2, 0.25], [0.02, 0.31], [-0.17, 0.25], [-0.32, 0.13], [-0.25, -0.02]];
      const wires: [number, number][] = [[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 6], [1, 3], [3, 5]];
      const at = (t - 0.5) / 0.42;
      wires.forEach(([from, to], i) => {
        const u = clamp01(at - i);
        if (!u) return;
        const [[x1, y1], [x2, y2]] = [dots[from]!, dots[to]!];
        line(p, x1, y1, x1 + (x2 - x1) * u, y1 + (y2 - y1) * u, 0.004, "#7ad8ff", { way, as: "glow", b: "#ffffff", in: "over" });
        if (u >= 1) {
          const v = (t * 0.9 + i * 0.31) % 1;
          put(p, "oval", x1 + (x2 - x1) * v, y1 + (y2 - y1) * v, 0.0085, 0.0085, "#ffe14d", { way, as: "glow", b: "#ffffff", in: "over" });
        }
      });
      dots.forEach(([x, y], i) => {
        const lit = at > i - 0.1;
        const size = 0.021 + (lit ? 0.004 * wave(t, 1.1, i / 7) : 0);
        put(p, "oval", x, y, size, size, lit ? RAINBOW[i % 6]! : "#6a788c", { way, as: lit ? "glow" : "soft", b: lit ? "#ffffff" : "#3a4658", in: "over" });
      });
      const n = Math.max(0, Math.min(5, Math.floor(at)));
      const [x, y] = dots[Math.min(6, n + 1)]!;
      if (x > 0.1) hand(p, near, x + 0.045, y - 0.13, 0.25, pointing);
      else hand(p, near, 0.035, -b.half - 0.005, 0.6, { ...front, curl: 0.8, point: 0.7 });
      p.lookX = 2.6 * x * way;
      p.lookY = 0.3 + 3 * y;
      p.turn = 0.4 * x * way;
      p.eyes = at > 7 ? 1.18 : 1.04;
    },
  },
  flipPages: {
    lasts: 4.4,
    play: (p, t, b, near, far, way) => {
      // It leafs through a thick book and finds the place.
      const found = t > 3;
      const y = chest(b) - 0.03;
      for (const s of [-1, 1]) {
        put(p, "box", 0.088 * s, y - 0.012, 0.098, 0.088, "#8a2be2", { k: 0.1, turn: 6 * s, b: "#4a1480" });
        for (const n of [0, 1, 2]) put(p, "box", (0.083 - 0.003 * n) * s, y - 0.004 + 0.005 * n, 0.082, 0.08, "#fffaf0", { k: 0.05, turn: 6 * s, b: "#d8ccb4" });
        for (let i = 0; i < 4; i++) put(p, "box", 0.077 * s, y + 0.05 - 0.026 * i, 0.054, 0.0038, found && s > 0 && i === 1 ? "#ffcf2e" : "#98a2b4", { k: 1, turn: 6 * s, as: "flat" });
      }
      if (!found) for (let i = 0; i < 4; i++) {
        const u = (t * 2.3 + i / 4) % 1;
        const c = Math.cos(Math.PI * u);
        put(p, "box", 0.078 * c, y + 0.012 + 0.045 * Math.sin(Math.PI * u), Math.max(0.004, 0.08 * Math.abs(c)), 0.08, i % 2 ? "#ffffff" : "#f4ecdc", { k: 0.05, turn: 22 * c, b: "#c8bca4", in: "over" });
      } else {
        put(p, "oval", 0.077, y + 0.024, 0.1, 0.05, "#ffe14d", { as: "aura", b: "#ffffff", in: "over", solid: 0.8 });
        stars(p, t, 3, 0.08, y + 0.03, 8, 0.2);
      }
      hand(p, far, 0.2, y - 0.05, 0.5, { ...front, curl: 0.5 });
      if (found) hand(p, near, 0.17, y - 0.09, 0.55, { ...front, ...pointing });
      else hand(p, near, 0.13 + 0.05 * wave(t, 2.3), y + 0.04, 0.6, { ...front, curl: 0.3 });
      p.nod = 0.22 - (found ? 0.12 : 0);
      p.lookX = found ? 0.5 * way : 0.8 * wave(t, 1.15);
      p.lookY = -0.9;
      p.eyes = found ? 1.2 : 1;
      p.y = 0.02 * beat(t, 3, 0.35);
    },
  },

  // Speaking.
  megaphone: {
    lasts: 4,
    play: (p, t, b, near, _far, way) => {
      const y = -b.half * 0.52;
      const loud = Math.max(0, wave(t, 1.6));
      hand(p, near, 0.2, y - 0.08, 0.35, grip);
      put(p, "box", 0.08, y + 0.005, 0.03, 0.023, "#ffffff", { way, k: 0.5, turn: 8, b: "#b8c8de", in: "over" });
      put(p, "cone", 0.19, y + 0.025, 0.085, 0.09, "#ff4a4a", { way, k: 0.26, turn: 98, b: "#a8101c", in: "over" });
      put(p, "oval", 0.283, y + 0.038, 0.022, 0.09, "#ffffff", { way, turn: 8, b: "#b8c8de", in: "over" });
      put(p, "oval", 0.287, y + 0.039, 0.014, 0.07, "#5a0a14", { way, turn: 8, as: "flat", in: "over" });
      stream(t, 3, 0.75, (i, u, size) => put(p, "arc", 0.29 + 0.11 * u, y + 0.04 + 0.014 * u, 0.05 + 0.075 * u, 0.0075, ["#ffe14d", "#ff8a2a", "#ff5a8a"][i % 3]!, { way, k: 0.6, turn: -82, as: "flat", solid: size, in: "over" }));
      p.turn = 0.2 * way;
      p.nod = -0.05 - 0.05 * loud;
      p.tall = 0.03 * loud;
      p.lean = -0.04 * way;
    },
  },
  speechBubble: {
    lasts: 4.4,
    play: (p, t, b, near, _far, way) => {
      const n = Math.floor(t / 1.4);
      const u = (t % 1.4) / 1.4;
      const size = popped(clamp01(u * 6)) * clamp01((1 - u) * 9);
      const s = n % 2 ? -1 : 1;
      const [x, y] = [0.33 * s, 0.17];
      const tone = ["#38b6ff", "#ff7ab8", "#3ddc84", "#ffa62b"][n % 4]!;
      put(p, "cone", x - 0.075 * s * way * way, y - 0.075 * size, 0.024 * size, 0.034 * size, tone, { way, turn: 180 - 34 * s, as: "flat", in: "over" });
      put(p, "box", x, y, 0.135 * size, 0.078 * size, tone, { way, k: 0.75, in: "over" });
      const shows = n % 3;
      if (shows === 0) for (const i of [-1, 0, 1]) put(p, "oval", x + 0.052 * i * size, y + 0.018 * Math.max(0, wave(t, 1.8, 0.16 * (i + 1))), 0.017 * size, 0.017 * size, "#ffffff", { way, as: "flat", in: "over" });
      else if (shows === 1) put(p, "heart", x, y, 0.046 * size, 0.046 * size, "#ffffff", { way, as: "flat", in: "over" });
      else for (const i of [0, 1, 2]) put(p, "box", x - way * 0.012 * i, y + 0.03 - 0.028 * i, (0.085 - 0.012 * i) * size * clamp01(u * 5 - i), 0.0075, "#ffffff", { way, k: 1, as: "flat", in: "over" });
      hand(p, s > 0 ? near : near === "left" ? "right" : "left", beside(b) - 0.01, -0.14 + 0.02 * wave(t, 1.4), -0.5);
      p.turn = 0.13 * s * way;
      p.roll = -0.05 * s * way;
      p.nod = 0.04 * wave(t, 1.4);
    },
  },
  barChart: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const goal = [0.05, 0.09, 0.075, 0.13, 0.18];
      const low = -0.13;
      // On either side it grows from left to right.
      const at = (i: number) => (way > 0 ? 0.23 + 0.058 * i : -0.462 + 0.058 * i);
      goal.forEach((high, i) => {
        const u = popped(clamp01((t - 0.35 - 0.38 * i) / 0.45));
        put(p, "box", at(i), low + high * u, 0.021, Math.max(0.002, high * u), RAINBOW[i]!, { k: 0.25, in: "over" });
      });
      line(p, at(0) - 0.035, low, at(4) + 0.035, low, 0.004, "#ffffff", { as: "flat", in: "over" });
      const u = ease(t, 2.5, 3.4);
      if (u > 0) for (let i = 0; i < 4; i++) {
        const v = clamp01(u * 4 - i);
        if (!v) continue;
        const [x1, y1, x2, y2] = [at(i), low + 2 * goal[i]! + 0.025, at(i + 1), low + 2 * goal[i + 1]! + 0.025];
        line(p, x1, y1, x1 + (x2 - x1) * v, y1 + (y2 - y1) * v, 0.0045, "#ffffff", { as: "glow", b: "#ffffff", in: "over" });
      }
      if (t > 3.4) stars(p, t, 3.4, at(4), low + 0.39, 7, 0.1);
      hand(p, near, way > 0 ? 0.24 + 0.16 * clamp01((t - 0.35) / 2.2) : 0.4 - 0.16 * clamp01((t - 0.35) / 2.2), -0.29 + 0.02 * wave(t, 1), 0.1, { ...front, ...pointing });
      p.turn = 0.26 * way;
      p.x = -0.07 * way;
      p.lookX = 0.85 * way;
      p.lookY = -0.3 + 0.9 * clamp01(t / 3);
      p.nod = 0.06 * beat(t, 3.5, 0.5);
    },
  },
  drawInAir: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      // A house, in one line of light.
      const corners: [number, number][] = [[0.22, -0.13], [0.42, -0.13], [0.42, 0.06], [0.32, 0.17], [0.22, 0.06], [0.22, -0.13], [0.42, 0.06], [0.22, 0.06]];
      const at = clamp01((t - 0.4) / 3) * (corners.length - 1);
      const n = Math.min(corners.length - 2, Math.floor(at));
      const spot = (i: number, u: number) => [corners[i]![0] + (corners[i + 1]![0] - corners[i]![0]) * u, corners[i]![1] + (corners[i + 1]![1] - corners[i]![1]) * u] as const;
      for (let i = 0; i <= n; i++) {
        const [x, y] = spot(i, i < n ? 1 : at - n);
        line(p, corners[i]![0], corners[i]![1], x, y, 0.0062, RAINBOW[i % 6]!, { way, as: "glow", b: "#ffffff", in: "over" });
      }
      const [x, y] = spot(n, at - n);
      if (t < 3.5) {
        put(p, "oval", x, y, 0.06, 0.06, "#ffe14d", { way, as: "aura", b: "#ffffff", in: "over" });
        hand(p, near, x + 0.03, y - 0.1, 0.12, { ...front, ...pointing });
      } else {
        hand(p, near, beside(b) + 0.09, -0.24, -0.7);
        put(p, "heart", 0.32, -0.04, 0.034 * popped(clamp01((t - 3.5) / 0.35)), 0.034 * popped(clamp01((t - 3.5) / 0.35)), "#ff5a8a", { way, as: "glow", b: "#ffd0e0", in: "over" });
      }
      p.x = -0.06 * way;
      p.turn = 0.24 * way;
      p.lookX = Math.min(1, 2.2 * x) * way;
      p.lookY = 4 * y;
      p.roll = -0.05 * way;
    },
  },

  // Working on a task.
  laptop: {
    lasts: 4.6,
    play: (p, t, b) => {
      const y = chest(b) - 0.06;
      put(p, "oval", 0, y + 0.13, 0.3, 0.2, "#38b6ff", { as: "aura", b: "#bfe8ff", solid: 0.45 + 0.1 * wave(t, 0.9) });
      put(p, "box", 0, y, 0.165, 0.1, "#dfe6f0", { k: 0.12, b: "#8a98b0", in: "over" });
      put(p, "box", 0, y, 0.15, 0.086, "#c4d0e0", { k: 0.1, b: "#9aa8c0", in: "over" });
      put(p, "oval", 0, y, 0.03, 0.03, "#ff4a4a", { as: "glow", b: "#ffe0d0", in: "over", solid: 0.8 + 0.2 * wave(t, 0.8) });
      put(p, "oval", 0, y, 0.013, 0.013, "#ffffff", { as: "flat", in: "over" });
      put(p, "box", 0, y - 0.107, 0.2, 0.013, "#aab8cc", { k: 0.5, b: "#6a788c", in: "over" });
      hand(p, "left", 0.13 + 0.014 * wave(t, 0.7), y + 0.075 + 0.014 * wave(t, 4.1), 0.5, { front: 1, curl: 0.45 });
      hand(p, "right", 0.13 + 0.014 * wave(t, 0.6, 0.3), y + 0.075 + 0.014 * wave(t, 3.7, 0.5), 0.5, { front: 1, curl: 0.45 });
      // Signs of its work leave the screen.
      stream(t, 5, 1.7, (i, up, size) => {
        const x = 0.24 * (2 * chance(i) - 1);
        const at = [x + 0.03 * Math.sin(5 * up), y + 0.14 + 0.34 * up] as const;
        if (i % 3 === 0) put(p, "zed", ...at, 0.018 * size, 0.018 * size, "#7ad8ff", { as: "flat", in: "back" });
        else if (i % 3 === 1) put(p, "box", ...at, 0.03 * size, 0.0065, "#3ddc84", { k: 1, as: "glow", b: "#ffffff", in: "back" });
        else put(p, "ring", ...at, 0.014 * size, 0.018 * size, "#ffe14d", { k: 0.3, as: "flat", in: "back" });
      });
      p.nod = 0.19;
      p.lookX = 0.5 * wave(t, 0.5);
      p.lookY = -0.8;
    },
  },
  holoPanels: {
    lasts: 5,
    play: (p, t, b, near, far, way) => {
      const swipes = ease(t % 2.2, 1.1, 1.7);
      const n = Math.floor(t / 2.2);
      const panel = (x: number, y: number, size: number, kind: number, solid: number) => {
        if (size < 0.05 || solid < 0.03) return;
        const at = { way, in: "over", as: "flat" } as const;
        put(p, "box", x, y, 0.105 * size, 0.08 * size, "#1f8ae8", { ...at, k: 0.16, solid: 0.42 * solid });
        put(p, "box", x, y + 0.066 * size, 0.1 * size, 0.009 * size, "#7ad8ff", { ...at, k: 0.6, solid: 0.9 * solid });
        if (kind % 3 === 0) for (const i of [0, 1, 2, 3]) put(p, "box", x + (-0.066 + 0.044 * i) * size, y + (-0.045 + 0.02 * Math.abs(wave(t, 0.6, i * 0.2))) * size, 0.013 * size, (0.008 + 0.024 * Math.abs(wave(t, 0.6, i * 0.2))) * size, RAINBOW[i + 1]!, { ...at, solid });
        else if (kind % 3 === 1) {
          put(p, "arc", x, y - 0.012 * size, 0.043 * size, 0.0085 * size, "#ffe14d", { ...at, k: Math.PI * (0.15 + 0.8 * ((t * 0.5) % 1)), solid });
          put(p, "oval", x, y - 0.012 * size, 0.014 * size, 0.014 * size, "#ffffff", { ...at, solid });
        } else for (const i of [0, 1, 2]) put(p, "box", x - 0.012 * i * size, y + (0.03 - 0.03 * i) * size, (0.075 - 0.012 * i) * size, 0.006 * size, "#ffffff", { ...at, k: 1, solid });
      };
      panel(-0.36, 0.06 + 0.01 * wave(t, 0.4), 0.85, n + 2, 1);
      panel(0.35 - 0.05 * swipes, 0.09 + 0.18 * swipes, 1 - 0.7 * swipes, n, 1 - swipes);
      panel(0.35, -0.16 + 0.25 * swipes, 0.5 + 0.5 * swipes, n + 1, 0.55 + 0.45 * swipes);
      hand(p, near, 0.33, -0.2 + 0.2 * swipes, 0.15, { ...front, curl: 0.15 + 0.3 * swipes });
      hand(p, far, 0.33, -0.12 + 0.03 * wave(t, 1.5), 0.15, pointing);
      const left = t % 2.2 < 0.7;
      p.turn = (left ? -0.24 : 0.24) * way;
      p.lookX = (left ? -0.9 : 0.9) * way;
      p.lookY = 0.3;
      p.eyes = 1.05;
    },
  },
  hammer: {
    lasts: 4.2,
    play: (p, t, b, near, far, way) => {
      const each = 0.8;
      const n = Math.min(4, Math.floor((t - 0.2) / each));
      const u = t < 0.2 ? 0 : ((t - 0.2) % each) / each;
      const up = t < 4 ? ease(u, 0, 0.55) * (u < 0.62 ? 1 : 0) + (u >= 0.62 ? Math.max(0, 1 - (u - 0.62) / 0.12) : 0) : 0;
      const [x, y] = [-0.02, chest(b) - 0.12];
      const deep = Math.min(0.055, 0.016 * (n + (u > 0.72 ? 1 : 0)));
      put(p, "box", x, y - 0.05, 0.2, 0.034, "#d89a52", { way, k: 0.2, b: "#8a5420", in: "over" });
      for (const k of [-1, 1]) put(p, "box", x + 0.09 * k, y - 0.05, 0.05, 0.003, "#a8682a", { way, as: "flat", k: 1, in: "over" });
      put(p, "box", x, y + 0.03 - deep, 0.0065, 0.05, "#dfe6ee", { way, as: "metal", b: "#6a7480" });
      put(p, "box", x, y + 0.08 - deep, 0.021, 0.007, "#dfe6ee", { way, k: 0.6, as: "metal", b: "#6a7480", in: "over" });
      hand(p, near, 0.21 + 0.03 * up, y + 0.05 + 0.19 * up, 0.95 - 0.95 * up, grip);
      put(p, "box", 0, 0.085, 0.0115, 0.11, "#c8783a", { on: near, k: 0.7, b: "#7a4018" });
      put(p, "box", -0.012, 0.19, 0.058, 0.03, "#8a98ac", { on: near, k: 0.25, as: "metal", b: "#3a4658", in: "over" });
      hand(p, far, 0.15, y - 0.03, 0.9, { ...front, curl: 0.6 });
      if (u > 0.7 && u < 0.98) burst(u, 0.7, 7, 0.3, (i, dx, dy, out, size) => put(p, "sparkle", x * way + dx * 0.13 * out, y + 0.08 + Math.abs(dy) * 0.12 * out, 0.024 * size, 0.024 * size, i % 2 ? "#ffe14d" : "#ff8a2a", { as: "flat", in: "over" }));
      p.nod = 0.16 + 0.07 * (1 - up);
      p.lookY = -0.9;
      p.y = u > 0.7 && u < 0.85 ? -0.012 : 0;
      p.lean = 0.05 * way * up;
      shut(p, u > 0.68 && u < 0.85 ? 0.2 : 1);
    },
  },
  gears: {
    lasts: 4.8,
    play: (p, t, b, near, far, way) => {
      const y = chest(b) - 0.04;
      const wheel = (x: number, high: number, size: number, teeth: number, turn: number, tone: string, deep: string) => {
        put(p, "flower", x, high, size, size, tone, { way, k: teeth + 0.5, turn, b: deep });
        put(p, "oval", x, high, 0.62 * size, 0.62 * size, deep, { way, as: "flat", solid: 0.55 });
        put(p, "oval", x, high, 0.24 * size, 0.24 * size, "#ffffff", { way, b: "#9aa8ba" });
        for (let i = 0; i < 3; i++) {
          const a = ((turn + 120 * i) * Math.PI) / 180;
          put(p, "oval", x + 0.44 * size * Math.cos(a), high + 0.44 * size * Math.sin(a), 0.085 * size, 0.085 * size, "#ffffff", { way, as: "flat", solid: 0.7 });
        }
      };
      const a = 65 * t;
      wheel(-0.06, y, 0.095, 10, a, "#ffa62b", "#b85a08");
      wheel(0.088, y + 0.05, 0.068, 7, (-a * 10) / 7 + 12, "#38b6ff", "#1a5ac0");
      wheel(0.052, y - 0.088, 0.055, 6, (-a * 10) / 6 + 8, "#3ddc84", "#15803a");
      hand(p, near, 0.23, y - 0.02 + 0.03 * wave(t, 0.9), 0.75 + 0.2 * wave(t, 0.9), grip);
      put(p, "box", -0.01, 0.07, 0.013, 0.07, "#c8d4e2", { on: near, k: 0.6, as: "metal", b: "#5a6a80", in: "over" });
      put(p, "arc", -0.01, 0.155, 0.024, 0.0115, "#c8d4e2", { on: near, k: 2.3, turn: 180, as: "metal", b: "#5a6a80", in: "over" });
      hand(p, far, 0.2, y - 0.08, 0.7, { ...front, curl: 0.4 });
      stream(t, 3, 1.3, (i, up, size) => put(p, "cloud", way * -0.12 + 0.02 * i * 0.3, y + 0.1 + 0.1 * up, (0.02 + 0.02 * up) * size, (0.015 + 0.016 * up) * size, "#ffffff", { as: "flat", solid: 0.5 }));
      p.nod = 0.18;
      p.lookX = 0.5 * wave(t, 0.6);
      p.lookY = -0.9;
      p.roll = 0.05 * wave(t, 0.5);
    },
  },
  stampPapers: {
    lasts: 4.6,
    play: (p, t, b, near, far, way) => {
      const each = 1.1;
      const n = Math.floor(t / each);
      const u = (t % each) / each;
      const down = ease(u, 0.22, 0.36) - ease(u, 0.46, 0.62);
      const y = chest(b) - 0.11;
      const slides = ease(u, 0.62, 0.95);
      const paper = (x: number, turn: number, stamped: boolean, which: number) => {
        put(p, "box", x, y, 0.082, 0.09, "#ffffff", { way, k: 0.07, turn, b: "#d4deec" });
        for (const i of [0, 1, 2]) put(p, "box", x - 0.01, y + 0.06 - 0.022 * i, 0.05, 0.0036, "#9aa8ba", { way, k: 1, turn, as: "flat" });
        if (!stamped) return;
        put(p, "ring", x + 0.01, y - 0.035, 0.036, 0.036, ["#e8303a", "#1f9a4a", "#2f6be8"][which % 3]!, { way, k: 0.11, turn, as: "flat" });
        put(p, "check", x + 0.01, y - 0.035, 0.024, 0.024, ["#e8303a", "#1f9a4a", "#2f6be8"][which % 3]!, { way, as: "flat" });
      };
      paper(0.02 + 0.03 * (1 - slides), -2, false, 0);
      paper(-0.01 - 0.42 * slides, 3 + 24 * slides, u > 0.36, n);
      hand(p, near, 0.08 + 0.04 * (1 - down), y + 0.21 - 0.09 * down, 0.6, grip);
      put(p, "box", -0.01 + 0.03 * (1 - down), y + 0.09 - 0.095 * down + 0.04, 0.012, 0.05, "#c8783a", { way, k: 0.8, b: "#7a4018" });
      put(p, "box", -0.01 + 0.03 * (1 - down), y + 0.04 - 0.06 * down, 0.046, 0.017, "#7a4018", { way, k: 0.4, in: "over" });
      hand(p, far, 0.17 + 0.17 * slides, y + 0.01, 0.75, { ...front, curl: 0.3 });
      p.nod = 0.18 + 0.06 * down;
      p.y = -0.012 * down;
      p.lookX = -0.6 * slides * way;
      p.lookY = -0.9;
      p.turn = -0.12 * slides * way;
    },
  },

  // Looking at the screen.
  radar: {
    lasts: 5,
    play: (p, t, b, near, far) => {
      const y = chest(b) - 0.05;
      const a = -2.6 * t;
      put(p, "oval", 0, y, 0.145, 0.145, "#c8d4e2", { as: "metal", b: "#4a5a70", in: "over" });
      put(p, "oval", 0, y, 0.128, 0.128, "#06331c", { b: "#021a0e", as: "flat", in: "over" });
      for (const r of [0.042, 0.082, 0.12]) put(p, "ring", 0, y, r, r, "#2ee87a", { k: 0.018, as: "flat", solid: 0.6, in: "over" });
      for (const turn of [0, 90]) put(p, "box", 0, y, 0.12, 0.0018, "#2ee87a", { turn, as: "flat", solid: 0.5, in: "over" });
      for (let i = 0; i < 9; i++) {
        const c = a + 0.085 * i;
        put(p, "box", 0.06 * Math.cos(c), y + 0.06 * Math.sin(c), 0.06, 0.0065, "#5affa0", { turn: (c * 180) / Math.PI, k: 1, as: "flat", solid: 0.75 - 0.08 * i, in: "over" });
      }
      for (const [x, high] of [[0.05, 0.045], [-0.07, 0.03], [0.02, -0.075]] as const) {
        const behind = ((((Math.atan2(high, x) - a) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI)) / (2 * Math.PI);
        const lit = 1 - behind;
        put(p, "oval", x, y + high, 0.008 + 0.008 * lit, 0.008 + 0.008 * lit, "#ffe14d", { as: "glow", b: "#ffffff", solid: Math.max(0.12, lit), in: "over" });
        if (behind < 0.25) put(p, "ring", x, y + high, 0.015 + 0.14 * behind, 0.015 + 0.14 * behind, "#ffe14d", { k: 0.08, as: "flat", solid: 1 - 4 * behind, in: "over" });
      }
      hand(p, near, 0.205, y - 0.045, 0.6, { ...front, curl: 0.35 });
      hand(p, far, 0.205, y - 0.045, 0.6, { ...front, curl: 0.35 });
      p.nod = 0.16;
      p.lookX = 0.7 * Math.cos(a);
      p.lookY = -0.8 + 0.3 * Math.sin(a);
      p.eyes = 1.08;
    },
  },
  takePhoto: {
    lasts: 4,
    play: (p, t, b, near, far, way) => {
      const each = 1.5;
      const n = Math.floor(t / each);
      const flash = beat(t % each, 0.75, 0.28);
      const up = ease(t, 0.1, 0.5);
      const y = -0.3 + (b.eyeY + 0.28) * up;
      put(p, "box", 0, y, 0.115, 0.07, "#39404f", { k: 0.25, b: "#14171d", in: "front" });
      put(p, "box", 0.052, y + 0.076, 0.034, 0.016, "#39404f", { way, k: 0.4, b: "#14171d" });
      put(p, "box", -0.07, y + 0.075, 0.016, 0.009, "#ff4a4a", { way, k: 0.6 });
      put(p, "box", 0, y - 0.045, 0.113, 0.009, "#c89a64", { as: "flat" });
      put(p, "oval", 0, y - 0.004, 0.056, 0.056, "#8a98ac", { as: "metal", b: "#2a3448" });
      put(p, "oval", 0, y - 0.004, 0.043, 0.043, "#1a2a5a", { b: "#4a7ad8" });
      put(p, "oval", -0.014, y + 0.013, 0.012, 0.01, "#ffffff", { as: "flat", solid: 0.85 });
      put(p, "oval", 0, y - 0.004, 0.02 - 0.012 * flash, 0.02 - 0.012 * flash, "#060a18", { as: "flat" });
      for (const side of [near, far]) hand(p, side, 0.135, y - 0.035, 0.55, { ...front, curl: 0.7, point: side === near ? 0.6 : 0 });
      if (flash > 0.02) {
        put(p, "oval", 0.052 * way, y + 0.08, 0.65 * flash, 0.65 * flash, "#ffffff", { as: "aura", b: "#ffffff", in: "over" });
        put(p, "sparkle", 0.052 * way, y + 0.08, 0.13 * flash, 0.13 * flash, "#ffffff", { as: "flat", in: "over" });
      }
      for (let i = 0; i <= n; i++) {
        const u = clamp01((t - each * i - 0.95) / 0.7);
        if (u <= 0) continue;
        const [x, high] = [(i % 2 ? -1 : 1) * (0.12 + 0.25 * u), -0.1 + 0.2 * u - 0.08 * i];
        put(p, "box", x, high, 0.06 * u, 0.068 * u, "#ffffff", { way, k: 0.08, turn: (i % 2 ? 12 : -10) * u, b: "#d4deec", in: "over" });
        put(p, "box", x, high + 0.01, 0.048 * u, 0.045 * u, RAINBOW[(2 * i + 4) % 6]!, { way, k: 0.08, turn: (i % 2 ? 12 : -10) * u, b: "#ffe14d", in: "over" });
      }
      p.turn = 0.1 * wave(t, 0.5) * way;
      p.nod = 0.05 * flash;
      p[near === "left" ? "openLeft" : "openRight"] = 0.1;
    },
  },
  flashlight: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      // The light goes to and fro, and there is something.
      const found = t > 3.3;
      const a = found ? -36 : -46 + 26 * wave(t, 0.42);
      const r = (a * Math.PI) / 180;
      const [x, y] = [0.17, -0.2];
      hand(p, near, x, y - 0.0, 0.35, grip);
      const dir = [Math.cos(r + Math.PI / 2), Math.sin(r + Math.PI / 2)] as const;
      put(p, "box", x + 0.05 * dir[0], y + 0.05 * dir[1], 0.018, 0.07, "#ff5a5f", { way, k: 0.4, turn: a, b: "#9a1018" });
      put(p, "cone", x + 0.13 * dir[0], y + 0.13 * dir[1], 0.036, 0.028, "#c8d4e2", { way, k: 1.4, turn: a + 180, as: "metal", b: "#5a6a80", in: "over" });
      for (const [wide, solid] of [[0.17, 0.2], [0.11, 0.24], [0.055, 0.3]] as const) put(p, "cone", x + 0.36 * dir[0], y + 0.36 * dir[1], wide, 0.21, "#fff2a8", { way, k: 0.12, turn: a + 180, as: "flat", solid, in: "over" });
      for (let i = 0; i < 5; i++) {
        const u = (0.2 * t + chance(i)) % 1;
        const off = 0.1 * (chance(i + 3) - 0.5);
        put(p, "oval", x + (0.2 + 0.32 * u) * dir[0] + off * dir[1], y + (0.2 + 0.32 * u) * dir[1] - off * dir[0], 0.004, 0.004, "#ffffff", { way, as: "flat", solid: 0.8, in: "over" });
      }
      if (found) {
        const pop = popped(clamp01((t - 3.3) / 0.35));
        put(p, "star", x + 0.42 * dir[0], y + 0.42 * dir[1], 0.055 * pop, 0.055 * pop, "#ffcf2e", { way, k: 0.45, in: "over", turn: 12 * wave(t, 0.9), b: "#e08a10" });
        stars(p, t, 3.4, (x + 0.42 * dir[0]) * way, y + 0.42 * dir[1], 8, 0.13);
      }
      p.lookX = 1.8 * dir[0] * 0.9 * way;
      p.lookY = found ? 0.6 : 0.3;
      p.turn = (0.12 + 0.35 * dir[0]) * way;
      p.eyes = found ? 1.22 : 1.08;
      p.lean = 0.04 * way;
    },
  },

  // Asking you, and how it went.
  questionSign: {
    lasts: 4.4,
    play: (p, t, b, near, _far, way) => {
      const tip = 6 * wave(t, 0.55);
      const [x, y] = [0.01, 0.19];
      hand(p, near, 0.31, -0.1 + 0.012 * wave(t, 1.1), 0, grip);
      put(p, "box", 0, 0.05, 0.0085, 0.1, "#c89a64", { on: near, upright: true, k: 0.6, b: "#8a5a24" });
      put(p, "box", x, y, 0.1, 0.095, "#ffcf2e", { on: near, upright: true, k: 0.35, turn: tip, b: "#f09a10", in: "over" });
      put(p, "box", x, y, 0.088, 0.083, "#ffffff", { on: near, upright: true, k: 0.35, turn: tip, b: "#fff0c0", in: "over" });
      put(p, "ask", x, y, 0.05, 0.064 * (1 + 0.06 * wave(t, 1.1)), "#e8403a", { on: near, upright: true, turn: tip, as: "flat", in: "over" });
      p.roll = 0.13 * way;
      p.turn = 0.08 * way;
      p.eyes = 1.14;
      p.lookY = 0.1;
      p.tall = 0.02;
    },
  },
  trophy: {
    lasts: 2.8,
    play: (p, t, b) => {
      const y = Math.max(0.2, b.half + 0.055) + 0.015 * wave(t, 1.2);
      put(p, "oval", 0, y + 0.03, 0.34, 0.3, "#ffb52e", { on: "air", as: "aura", b: "#fff6c8", in: "back" });
      for (let i = 0; i < 8; i++) put(p, "cone", 0.2 * Math.cos(0.7 * t + (i * Math.PI) / 4), y + 0.04 + 0.2 * Math.sin(0.7 * t + (i * Math.PI) / 4), 0.02, 0.09, "#ffe88a", { turn: ((0.7 * t + (i * Math.PI) / 4) * 180) / Math.PI - 90, as: "flat", solid: 0.45, in: "back" });
      for (const s of [-1, 1]) put(p, "ring", 0.062 * s, y + 0.065, 0.03, 0.034, "#ffcf4a", { k: 0.24, as: "metal", b: "#9a6410", in: "over" });
      put(p, "dome", 0, y + 0.058, 0.066, 0.052, "#ffd95e", { turn: 180, as: "metal", b: "#b87514", in: "over" });
      put(p, "oval", 0, y + 0.108, 0.066, 0.012, "#fff0b8", { b: "#c88a1a", in: "over" });
      put(p, "box", 0, y - 0.005, 0.012, 0.025, "#ffcf4a", { as: "metal", b: "#9a6410", in: "over" });
      put(p, "box", 0, y - 0.034, 0.042, 0.014, "#8a5420", { k: 0.3, b: "#4a2a0c", in: "over" });
      put(p, "star", 0, y + 0.062, 0.026, 0.026, "#ffffff", { k: 0.45, as: "flat", in: "over" });
      both(p, 0.1, y - 0.1, 0.35, { front: 0, curl: 0.7 });
      p.size = 0.84;
      p.y = 0.03 * Math.abs(wave(t, 1.2));
      p.lookY = 0.9;
      p.eyes = 1.16;
      confetti(p, t - 0.3, 0, 0.1, 1, 16);
    },
  },
  bigCheck: {
    lasts: 2.6,
    play: (p, t, b, near, _far, way) => {
      const draws = clamp01((t - 0.2) / 0.45);
      const y = chest(b) + 0.01;
      const pop = popped(clamp01(t / 0.35));
      put(p, "oval", 0, y, 0.24, 0.24, "#3ddc84", { as: "aura", b: "#d8ffe8", solid: 0.8 });
      put(p, "oval", 0, y, 0.112 * pop, 0.112 * pop, "#2fc870", { b: "#148a44", in: "over" });
      put(p, "ring", 0, y, 0.112 * pop, 0.112 * pop, "#ffffff", { k: 0.07, as: "flat", in: "over" });
      const [a, c, e] = [[-0.052, -0.004], [-0.015, -0.042], [0.056, 0.04]] as const;
      const [first, second] = [clamp01(draws / 0.35), clamp01((draws - 0.35) / 0.65)];
      if (first) line(p, a[0], y + a[1], a[0] + (c[0] - a[0]) * first, y + a[1] + (c[1] - a[1]) * first, 0.0125, "#ffffff", { as: "flat", in: "over" });
      if (second) line(p, c[0], y + c[1], c[0] + (e[0] - c[0]) * second, y + c[1] + (e[1] - c[1]) * second, 0.0125, "#ffffff", { as: "flat", in: "over" });
      const u = clamp01((t - 0.6) / 0.6);
      if (u > 0 && u < 1) put(p, "ring", 0, y, 0.12 + 0.2 * u, 0.12 + 0.2 * u, "#8affc0", { k: 0.03, as: "glow", b: "#ffffff", solid: 1 - u, in: "over" });
      stars(p, t, 0.65, 0, y, 10, 0.32, "#ffe14d");
      hand(p, near, beside(b), -0.04 + 0.02 * beat(t, 0.8, 0.3), 0, { curl: 1, thumb: 1 });
      p.nod = 0.15 * (beat(t, 0.7, 0.4) + beat(t, 1.25, 0.4));
      p.roll = 0.07 * way;
      p.eyes = 1.1;
    },
  },
  partyPopper: {
    lasts: 2.8,
    play: (p, t, b, near, far, way) => {
      const pops = t > 0.6;
      hand(p, near, 0.29, -0.12 - 0.03 * beat(t, 0.6, 0.25), -0.15, grip);
      put(p, "cone", 0.02, 0.055, 0.045, 0.075, "#a06bff", { on: near, turn: 180, k: 0.12, b: "#ffe14d", as: "stripes" });
      put(p, "oval", 0.02, 0.13, 0.044, 0.012, "#ffe14d", { on: near, in: "over" });
      if (pops) {
        const [x, y] = [0.33 * way, 0.03];
        burst(t, 0.6, 7, 0.4, (_i, dx, dy, out, size) => put(p, "sparkle", x + dx * 0.12 * out, y + dy * 0.12 * out, 0.045 * size, 0.045 * size, "#ffffff", { as: "glow", b: "#ffffff", in: "over" }));
        for (let i = 0; i < 26; i++) {
          const u = clamp01((t - 0.6) / (1.7 + 0.5 * chance(i)));
          if (u >= 1) continue;
          const a = -0.55 + 1.5 * chance(i + 2);
          const far_ = (0.25 + 0.38 * chance(i + 9)) * (1 - (1 - u) ** 3);
          put(p, i % 4 ? "box" : i % 8 ? "star" : "curve", x - way * Math.sin(a) * far_ + 0.02 * Math.sin(7 * u + i), y + Math.cos(a) * far_ * 0.85 - 0.62 * u * u, i % 4 ? 0.013 : 0.022, i % 4 ? 0.0085 : i % 8 ? 0.022 : 0.005, RAINBOW[i % 6]!, { k: 0.45, as: "flat", in: i % 3 ? "over" : "back", turn: 60 * i + 420 * u, solid: clamp01(4 * (1 - u)) });
        }
      }
      if (pops) hand(p, far, b.wide + 0.11, 0.06 + 0.025 * wave(t, 2.4), 0, { curl: 1 });
      p.eyes = pops ? 1.2 : 1;
      p.y = pops ? 0.035 * Math.abs(wave(t - 0.6, 1.1)) : -0.015;
      p.roll = -0.07 * way;
      shut(p, during(t, 0.35, 0.65) ? 0.05 : 1);
    },
  },
  rainCloud: {
    lasts: 4.4,
    play: (p, t, b, near) => {
      p.size = 0.86;
      const y = b.half + 0.15;
      const bolt = during(t, 1.5, 1.66) || during(t, 1.76, 1.86) || during(t, 3.1, 3.25);
      put(p, "cloud", -0.05, y + 0.02, 0.15, 0.075, "#7a88a0", { b: "#4a5670", in: "over" });
      put(p, "cloud", 0.05, y, 0.17, 0.08, "#9aa8be", { b: "#5a6880", in: "over" });
      for (let i = 0; i < 12; i++) {
        const u = (1.3 * t + chance(i)) % 1;
        const x = -0.17 + (0.34 * (i + 0.5)) / 12;
        const low = b.half * Math.sqrt(Math.max(0, 1 - (x / b.wide) ** 2)) + 0.01;
        const high = y - 0.05 - (y - 0.05 - (i % 3 ? low : -0.5)) * u;
        put(p, "drop", x, high, 0.007, 0.017, "#7fc4ff", { b: "#3a8ad8", as: "flat", in: i % 3 ? "over" : "back" });
        if (i % 3 && u > 0.85) for (const s of [-1, 1]) put(p, "oval", x + 0.014 * s, low + 0.012, 0.005, 0.004, "#bfe4ff", { as: "flat", in: "over" });
      }
      if (bolt) {
        put(p, "bolt", 0.24, y - 0.12, 0.045, 0.11, "#ffe14d", { as: "glow", b: "#ffffff", in: "over" });
        put(p, "oval", 0.1, y, 0.36, 0.26, "#ffffff", { as: "aura", b: "#ffffff", solid: 0.6, in: "back" });
      }
      p.nod = 0.22;
      p.tall = -0.05;
      p.lookY = -0.7;
      p.roll = 0.05 * wave(t, 0.3);
      if (t > 1 && t < 3) hand(p, near, beside(b), -0.12, -0.8);
      if (bolt) p.eyes = 1.25;
      else shut(p, 0.55);
    },
  },
  shortCircuit: {
    lasts: 3.8,
    play: (p, t, b, near, far, way) => {
      // Two ends that do not fit yet.
      const tries = 0.5 + 0.5 * wave(t, 0.85, 0.25);
      const gap = 0.045 + 0.085 * (1 - tries);
      const y = chest(b) + 0.03;
      put(p, "tube", 0.3, y - 0.17, 0.012, 0.15, "#ff8a2a", { way, k: -0.35 });
      put(p, "tube", -0.3, y - 0.17, 0.012, 0.15, "#38b6ff", { way, k: 0.35 });
      put(p, "box", gap + 0.045, y, 0.044, 0.037, "#ff8a2a", { way, k: 0.4, b: "#b84a08", in: "over" });
      for (const s of [-1, 1]) put(p, "box", gap - 0.017, y + 0.016 * s, 0.021, 0.006, "#dfe6ee", { way, k: 0.4, as: "metal", b: "#6a7480", in: "over" });
      put(p, "box", -gap - 0.045, y, 0.05, 0.043, "#38b6ff", { way, k: 0.4, b: "#1a5ac0", in: "over" });
      for (const s of [-1, 1]) put(p, "box", -gap - 0.003, y + 0.016 * s, 0.009, 0.008, "#0c2a5a", { way, as: "flat", k: 0.4, in: "over" });
      hand(p, near, gap + 0.13, y - 0.015, 0.9, grip);
      hand(p, far, gap + 0.13, y - 0.015, 0.9, grip);
      if (tries > 0.8) {
        const n = Math.floor(t * 20);
        for (let i = 0; i < 5; i++) {
          const a = i * 1.26 + 6 * chance(n + i);
          line(p, 0, y, 0.09 * chance(n * 2 + i) * Math.cos(a) + 0.03 * Math.cos(a), y + 0.09 * chance(n * 2 + i) * Math.sin(a) + 0.03 * Math.sin(a), 0.0035, "#ffe14d", { as: "glow", b: "#ffffff", in: "over" });
        }
        put(p, "oval", 0, y, 0.15, 0.15, "#ffe14d", { as: "aura", b: "#ffffff", in: "over", solid: 0.8 });
      }
      stream(t, 4, 1.5, (i, up, size) => put(p, "cloud", 0.05 * Math.sin(4 * up + 2 * i), b.half - 0.01 + 0.2 * up, (0.024 + 0.035 * up) * size, (0.018 + 0.026 * up) * size, "#8a94a6", { b: "#5a6474", in: "behind", solid: 0.85 }));
      p.x = tries > 0.8 ? 0.005 * wave(t, 11) : 0;
      p.nod = 0.14;
      p.lookY = -0.8;
      p.eyes = tries > 0.8 ? 1.2 : 1;
      p.roll = 0.05 * wave(t, 0.85) * way;
    },
  },
} satisfies Record<string, Move>;
