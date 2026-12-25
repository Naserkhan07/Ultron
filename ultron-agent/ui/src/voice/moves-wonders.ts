import {
  beat, beside, both, burst, chance, chest, clamp01, during, ease, flame, front, grip, hand, hearts, line, pointing, put, RAINBOW, shut, stars,
  stream, sweat, wave, type Move, type Pose,
} from "./face-pose";
import { confetti } from "./moves-games";

// More of what Ultron does when there is nothing to do: magic, nature, tricks with its body, moods and toys.

const zeds = (p: Pose, t: number, x: number, y: number, way = 1) =>
  stream(t, 3, 2.6, (i, up, size) => put(p, "zed", x + 0.14 * up + 0.02 * Math.sin(6 * up), y + 0.2 * up, (0.018 + 0.022 * up) * size, (0.02 + 0.026 * up) * size, i % 2 ? "#bcd4ff" : "#8fb4ff", { way, as: "flat", in: "over" }));

export const WONDERS = {
  // Magic.
  rabbitHat: {
    lasts: 5.2,
    play: (p, t, b, near, far, way) => {
      const [x, y] = [-0.12, chest(b) - 0.08];
      const out = ease(t, 2, 2.6) - ease(t, 4.4, 4.9);
      const tap = beat(t, 0.6, 0.25) + beat(t, 1, 0.25) + beat(t, 1.4, 0.25);
      const top = y + 0.07 + 0.13 * out;
      const look = 0.004 * wave(t, 0.8);
      for (const s of [-1, 1]) {
        put(p, "oval", x + 0.022 * s, top + 0.085, 0.015, 0.05, "#ffffff", { way, turn: -8 * s + 5 * wave(t, 1.4), b: "#d8dfea", in: "over" });
        put(p, "oval", x + 0.022 * s, top + 0.085, 0.007, 0.036, "#ff9ac8", { way, turn: -8 * s + 5 * wave(t, 1.4), as: "flat", in: "over" });
      }
      put(p, "oval", x, top, 0.05, 0.048, "#ffffff", { way, b: "#c8d2e0", in: "over" });
      for (const s of [-1, 1]) put(p, "oval", x + 0.019 * s + look, top + 0.008, 0.007, 0.01, "#1b1f28", { way, as: "flat", in: "over" });
      put(p, "oval", x + look, top - 0.01, 0.007, 0.005, "#ff6a9a", { way, as: "flat", in: "over" });
      put(p, "cone", x, y - 0.03, 0.092, 0.085, "#2b2f3a", { way, turn: 180, k: 0.78, b: "#0c0e13", in: "over" });
      put(p, "box", x, y + 0.022, 0.094, 0.014, "#e8404a", { way, k: 0.3, in: "over", as: "flat" });
      put(p, "oval", x, y + 0.055, 0.135, 0.02, "#39404f", { way, b: "#14171d", in: "over" });
      hand(p, far, 0.24, y - 0.06, 0.7, front);
      hand(p, near, 0.2 - 0.05 * tap, -0.13 - 0.03 * tap, 0.75 + 0.25 * tap, grip);
      put(p, "box", 0, 0.07, 0.007, 0.09, "#1b1f28", { on: near, k: 1 });
      put(p, "box", 0, 0.155, 0.0075, 0.014, "#ffffff", { on: near, k: 0.6 });
      stream(t, 5, 0.8, (i, u, size) => put(p, "sparkle", 0.12 * (chance(i) - 0.5), 0.17 + 0.08 * u, 0.02 * size, 0.02 * size, "#ffe14d", { on: near, as: "flat", in: "over" }));
      stars(p, t, 2, x * way, y + 0.12, 10, 0.2, "#c9a0ff");
      p.lookX = -0.7 * way;
      p.lookY = -0.5;
      p.turn = -0.14 * way;
      p.eyes = t > 2 ? 1.16 : 1;
    },
  },
  cardFan: {
    lasts: 4.8,
    play: (p, t, b, near, far, way) => {
      const open = ease(t, 0.4, 1.1) - ease(t, 4.2, 4.6);
      const pick = ease(t, 1.8, 2.4);
      hand(p, near, 0.24, -0.2, 0.1, { ...front, curl: 0.7 });
      for (let i = 0; i < 5; i++) {
        const a = (i - 2) * 21 * open;
        const r = (a * Math.PI) / 180;
        const up = 0.12 + (i === 2 ? 0.08 * pick : 0);
        const [x, y] = [-Math.sin(-r) * up * 1, Math.cos(r) * up];
        const red = i % 2 === 0;
        put(p, "box", x, y, 0.036, 0.052, "#ffffff", { on: near, upright: true, turn: -a, k: 0.2, b: "#dfe6ee" });
        put(p, red ? "heart" : "gem", x, y, 0.016, red ? 0.016 : 0.02, red ? "#e8404a" : "#1b1f28", { on: near, upright: true, turn: -a, k: 4, as: "flat" });
      }
      // The one it draws turns into a star.
      hand(p, far, 0.05 - 0.2 * pick, t > 1.5 ? -0.09 + 0.03 * pick : -0.3, 0.7, { ...front, ...pointing });
      if (t > 2.7) {
        put(p, "star", way * 0.24, 0.12 + 0.02 * wave(t, 0.7), 0.05, 0.05, "#ffd84d", { k: 0.45, in: "over", turn: 60 * t });
        stars(p, t, 2.7, 0.24 * way, 0.1, 9, 0.17);
      }
      p.turn = 0.2 * way;
      p.lookX = 0.8 * way;
      p.lookY = t > 2.7 ? 0.6 : -0.3;
      p.roll = -0.08 * way;
      p.eyes = t > 2.7 ? 1.15 : 1;
    },
  },
  crystalBall: {
    lasts: 5,
    play: (p, t, b) => {
      const y = chest(b) - 0.05;
      const glow = 0.75 + 0.25 * wave(t, 0.7);
      put(p, "oval", 0, y, 0.24, 0.24, "#7a3cff", { b: "#c9a0ff", as: "aura", solid: 0.75 * glow });
      put(p, "cone", 0, y - 0.115, 0.085, 0.028, "#ffcf4a", { k: 0.7, as: "metal", b: "#8a5a10" });
      put(p, "oval", 0, y, 0.1, 0.1, "#5a2cc8", { b: "#28106a" });
      for (let i = 0; i < 3; i++) {
        const a = 0.9 * t + i * 2.1;
        put(p, "oval", 0.04 * Math.cos(a), y + 0.03 * Math.sin(1.4 * a), 0.05, 0.036, ["#ff7ae0", "#7ad8ff", "#b48aff"][i]!, { b: "#ffffff", as: "aura", solid: 0.8 });
      }
      for (let i = 0; i < 4; i++) put(p, "sparkle", 0.055 * Math.cos(1.1 * t + i * 1.7), y + 0.05 * Math.sin(0.8 * t + i * 2.3), 0.018 * Math.abs(wave(t, 0.6, i / 4)), 0.018 * Math.abs(wave(t, 0.6, i / 4)), "#ffffff", { as: "flat" });
      put(p, "oval", 0, y, 0.101, 0.101, "#e8d8ff", { as: "glass", b: "#ffffff" });
      const a = 2 * Math.PI * 0.4 * t;
      hand(p, "left", 0.17 + 0.02 * Math.cos(a), y + 0.04 + 0.035 * Math.sin(a), 0.75, front);
      hand(p, "right", 0.17 + 0.02 * Math.cos(a), y + 0.04 - 0.035 * Math.sin(a), 0.75, front);
      p.nod = 0.18;
      p.lookY = -0.9;
      p.lookX = 0.3 * wave(t, 0.4);
      p.eyes = 1.1;
      p.lean = 0.02 * wave(t, 0.4);
    },
  },
  fireball: {
    lasts: 4.6,
    play: (p, t, b) => {
      const grows = ease(t, 0.3, 2);
      const throws = clamp01((t - 2.5) / 0.5);
      const y = chest(b) + 0.02 + 0.62 * throws * throws;
      const size = 0.02 + 0.05 * grows + 0.004 * wave(t, 6);
      both(p, throws ? 0.2 : 0.05 + 1.3 * size, throws ? 0.12 : chest(b) + 0.02, throws ? -0.2 : 0.3, front);
      if (t < 3) {
        put(p, "oval", 0, y, 3.2 * size, 3.2 * size, "#ff5a1a", { as: "aura", b: "#ffb84d", in: "over" });
        for (let i = 0; i < 6; i++) {
          const a = 3 * t + (i * Math.PI) / 3;
          put(p, "drop", 0.7 * size * Math.cos(a), y + 0.7 * size * Math.sin(a), 0.4 * size, 1.1 * size, "#ff7a1a", { as: "flat", k: 0.3, turn: (a * 180) / Math.PI - 90, in: "over" });
        }
        put(p, "oval", 0, y, size, size, "#ffb52e", { as: "glow", b: "#fff6c8", in: "over" });
      }
      burst(t, 3, 16, 1.3, (i, dx, dy, out, s) => put(p, i % 2 ? "drop" : "sparkle", dx * 0.4 * out, 0.24 + dy * 0.26 * out - 0.12 * out * out, 0.028 * s, 0.036 * s, ["#ff5a1a", "#ffb52e", "#fff2a8"][i % 3]!, { as: "glow", in: "over", turn: 60 * i }));
      p.nod = throws ? -0.2 : 0.14;
      p.lookY = throws ? 1.2 : -0.8;
      p.eyes = 1.12;
      p.y = -0.02 * grows * (1 - throws) + 0.05 * beat(t, 2.5, 0.5);
    },
  },
  lightningHands: {
    lasts: 4,
    play: (p, t, b) => {
      const n = Math.floor(t * 13);
      const x = b.wide + 0.13;
      const y = 0.1;
      both(p, x, y + 0.008 * wave(t, 5), 0.35, { curl: 0.15 });
      if (t > 0.4) {
        for (let i = 0; i < 2; i++) {
          let [fromX, fromY] = [-x + 0.03, y + 0.08];
          for (let k = 1; k <= 7; k++) {
            const toX = -x + 0.03 + ((2 * x - 0.06) * k) / 7;
            const toY = k === 7 ? y + 0.08 : 0.24 + 0.07 * (chance(n * 7 + k + 50 * i) - 0.5) * (i ? 1.8 : 1);
            line(p, fromX, fromY, toX, toY, i ? 0.0028 : 0.0055, i ? "#9ad8ff" : "#7a9cff", { as: "glow", b: "#ffffff", in: "over" });
            [fromX, fromY] = [toX, toY];
          }
        }
        for (const s of [-1, 1]) put(p, "oval", s * (x - 0.03), y + 0.06, 0.1, 0.1, "#4a7aff", { as: "aura", b: "#c8e4ff", solid: 0.6 + 0.4 * chance(n), in: "over" });
        for (let i = 0; i < 3; i++) put(p, "sparkle", 0.4 * (2 * chance(n + i) - 1), 0.1 + 0.26 * chance(n + 9 * i), 0.026, 0.026, "#dff0ff", { as: "flat", in: "over" });
      }
      p.eyes = 1.18;
      p.tall = 0.03;
      p.x = 0.004 * wave(t, 9);
      p.lookY = 0.7;
    },
  },
  catchStar: {
    lasts: 4.8,
    play: (p, t, b, near, _far, way) => {
      const falls = clamp01((t - 0.3) / 1.1);
      const caught = t > 1.4;
      const [x, y] = [beside(b) + 0.02, 0.0];
      const show = ease(t, 1.9, 2.5);
      if (!caught && t > 0.3) {
        const [sx, sy] = [-0.5 + (x + 0.5) * falls, 0.42 - (0.42 - y - 0.03) * falls * falls];
        for (let i = 1; i < 7; i++) put(p, "sparkle", sx - 0.05 * i, sy + 0.035 * i * (0.4 + falls), 0.03 - 0.0036 * i, 0.03 - 0.0036 * i, RAINBOW[(i + 1) % 6]!, { way, as: "flat", in: "over", solid: 1 - i / 8 });
        put(p, "star", sx, sy, 0.045, 0.045, "#ffd84d", { way, k: 0.45, as: "glow", b: "#fff6c8", in: "over", turn: 400 * t });
      }
      hand(p, near, x - 0.05 * show, caught ? y - 0.06 * show - 0.03 * beat(t, 1.4, 0.3) : y, -0.15 - 0.2 * show, caught && !show ? grip : { ...front, curl: 0.1 });
      if (show > 0) {
        const high = 0.13 + 0.03 * wave(t, 0.6);
        put(p, "oval", -0.01, high, 0.15 * show, 0.15 * show, "#ffb52e", { on: near, upright: true, as: "aura", b: "#fff2a8", in: "over" });
        put(p, "star", -0.01, high, 0.055 * show, 0.055 * show, "#ffd84d", { on: near, upright: true, k: 0.45, in: "over", turn: 10 * wave(t, 0.5) });
        for (const s of [-1, 1]) put(p, "oval", -0.01 + 0.014 * s, high, 0.005 * show, 0.008 * show, "#3a1a0a", { on: near, upright: true, as: "flat", in: "over" });
        put(p, "curve", -0.01, high - 0.014, 0.01 * show, 0.0025, "#3a1a0a", { on: near, upright: true, as: "flat", in: "over", k: 0.8 });
      }
      p.turn = caught ? 0.24 * way : -0.2 * way + 0.45 * way * falls;
      p.lookX = caught ? 0.8 * way : (-0.9 + 1.7 * falls) * way;
      p.lookY = caught ? 0.3 : 1 - falls;
      p.eyes = 1.14;
      p.y = 0.03 * beat(t, 1.35, 0.3);
    },
  },
  levitate: {
    lasts: 5.6,
    play: (p, t, b) => {
      const up = ease(t, 0.4, 1.6) - ease(t, 4.7, 5.4);
      p.size = 1 - 0.12 * up;
      p.y = 0.1 * up + 0.015 * wave(t, 0.4) * up;
      both(p, beside(b) - 0.01, -0.21, -0.35, { curl: 0.45, point: 0.4, thumb: 0.4, front: 1 });
      for (let i = 0; i < 3; i++) {
        const u = (t * 0.35 + i / 3) % 1;
        put(p, "ring", 0, -0.08, 0.18 + 0.32 * u, 0.18 + 0.32 * u, "#b48aff", { k: 0.02, as: "glow", b: "#e8d8ff", solid: 0.8 * (1 - u) * up, in: "back" });
      }
      put(p, "oval", 0, -0.02, 0.36, 0.36, "#8a5aff", { as: "aura", b: "#ffd8ff", solid: 0.55 * up, in: "back" });
      for (let i = 0; i < 7; i++) {
        const a = 0.9 * t + (i * 2 * Math.PI) / 7;
        const near_ = Math.sin(a) < 0;
        put(p, i % 2 ? "gem" : "flower", 0.38 * Math.cos(a), -0.24 + 0.07 * Math.sin(a), 0.022 * (near_ ? 1.25 : 0.85), 0.022 * (near_ ? 1.25 : 0.85), RAINBOW[i % 6]!, { k: 5, turn: 70 * t, in: near_ ? "over" : "back" });
      }
      put(p, "oval", 0, -0.63, 0.24 - 0.06 * up, 0.02, "#000000", { on: "space", as: "aura", b: "#000000", solid: 0.6 * up, in: "back" });
      put(p, "oval", 0, 0.52, 0.018, 0.018, "#ffe14d", { on: "head", as: "glow", b: "#fff6c8", solid: up });
      shut(p, 0.02);
      p.nod = -0.04;
    },
  },
  teleport: {
    lasts: 4.6,
    play: (p, t, _b, _near, _far, way) => {
      // Gone on one side, there on the other, and back.
      const [a, c] = [during(t, 0.5, 1.2), during(t, 2.5, 3.2)];
      const gone = ease(t, 0.5, 0.85) * (t < 1.2 ? 1 : 0) + ease(t, 2.5, 2.85) * (c ? 1 : 0);
      const there = t >= 0.95 && t < 2.95;
      p.size = Math.max(0.04, 1 - gone);
      if (t >= 1.2 && t < 1.5) p.size = 0.2 + 0.85 * ease(t, 1.2, 1.4);
      if (t >= 3.2 && t < 3.5) p.size = 0.2 + 0.85 * ease(t, 3.2, 3.4);
      if (there) p.size *= 0.72;
      if (a || c) p.spin = 12 * gone;
      p.x = there ? 0.22 * way : 0;
      p.y = 0.3 * gone;
      p.cut = gone > 0.95 ? 1 : 0;
      for (const [at, x] of [[0.65, 0], [1.2, 0.22 * way], [2.65, 0.22 * way], [3.2, 0]] as const) {
        burst(t, at, 14, 0.8, (i, dx, dy, out, size) => put(p, "sparkle", x + dx * 0.3 * out, -0.2 + dy * 0.3 * out, 0.034 * size, 0.034 * size, i % 2 ? "#7ad8ff" : "#c9a0ff", { on: "space", as: "glow", b: "#ffffff", in: "over" }));
        const u = (t - at) / 0.5;
        if (u > 0 && u < 1) put(p, "ring", x, -0.2, 0.08 + 0.3 * u, 0.08 + 0.3 * u, "#7ad8ff", { on: "space", k: 0.05, as: "glow", b: "#ffffff", solid: 1 - u, in: "over" });
      }
      p.eyes = during(t, 1.4, 2.3) ? 1.2 : 1;
      p.lookX = during(t, 1.5, 2.4) ? -0.9 * way : 0;
    },
  },

  // Nature.
  umbrella: {
    lasts: 5.6,
    play: (p, t, b, near, _far, way) => {
      // The rain stays where it is; the umbrella goes with the figure, which is drawn smaller about its foot.
      p.size = 0.8;
      const [ux, uy] = [0.05, b.half + 0.17];
      const cover = { x: 0.04 * way, wide: 0.3 };
      for (let i = 0; i < 22; i++) {
        const x = -0.52 + (1.04 * (i + 0.5)) / 22;
        const u = (t * (1.1 + 0.3 * chance(i)) + chance(i + 40)) % 1;
        const under = Math.abs(x - cover.x) < cover.wide - 0.02;
        const low = under ? 0.17 + 0.09 * Math.sqrt(Math.max(0, 1 - ((x - cover.x) / cover.wide) ** 2)) : -0.62;
        const y = 0.42 - (0.42 - low) * u * (under ? 1.6 : 1);
        if (y > low) put(p, "box", x, y, 0.0045, 0.028, "#7fc4ff", { on: "space", k: 1, as: "flat", solid: 0.9, in: i % 2 ? "over" : "back" });
        else if (under && u < 0.95) for (const s of [-1, 1]) put(p, "oval", x + 0.014 * s, low + 0.016, 0.007, 0.005, "#bfe4ff", { on: "space", as: "flat", in: "over" });
      }
      const [hx, hy] = [b.wide + 0.09, -0.13];
      hand(p, near, hx, hy, 0.1, grip);
      line(p, hx + 0.012, hy - 0.09, ux, uy + 0.05, 0.0095, "#d8a868", { way, in: "back", b: "#8a5a24" });
      line(p, hx + 0.012, hy - 0.09, hx - 0.02, hy + 0.06, 0.0095, "#d8a868", { way, b: "#8a5a24" });
      put(p, "arc", hx + 0.036, hy - 0.092, 0.024, 0.0095, "#d8a868", { way, k: 1.5, turn: 180, b: "#8a5a24" });
      put(p, "dome", ux, uy, 0.36, 0.115, "#ff5a5f", { way, in: "over", b: "#c8283a", k: 0.35 });
      for (const n of [-0.5, 0.5]) put(p, "dome", ux + n * 0.36, uy - 0.006, 0.086, 0.096, "#ffffff", { way, in: "over", k: 0.35, as: "flat", solid: 0.9, turn: -8 * n });
      put(p, "oval", ux, uy + 0.122, 0.014, 0.017, "#ffe14d", { way, in: "over" });
      p.lookY = 0.8;
      p.lookX = 0.5 * wave(t, 0.3);
      p.roll = 0.05 * wave(t, 0.4);
      p.nod = -0.05;
    },
  },
  butterflyVisit: {
    lasts: 5.8,
    play: (p, t, b, near, _far, way) => {
      const comes = ease(t, 0.2, 2);
      const goes = ease(t, 4.2, 5.4);
      const [x, y] = [beside(b) - 0.03, 0.0];
      hand(p, near, x, y - 0.06, 0.1, pointing);
      const landed = comes > 0.98 && goes < 0.02;
      const at = [
        -0.5 + (x + 0.5) * comes + 0.07 * Math.sin(7 * t) * (landed ? 0 : 1 - comes + goes) + 0.3 * goes,
        0.32 + (y + 0.115 - 0.32) * comes + 0.06 * Math.sin(5 * t) * (landed ? 0 : 1 - comes + goes) + 0.36 * goes,
      ] as const;
      const open = Math.abs(Math.cos(landed ? 2.4 * t : 15 * t));
      put(p, "butterfly", at[0], at[1], 0.03 + 0.05 * open, 0.066, "#38b6ff", { way, b: "#a06bff", in: "over", turn: 14 });
      put(p, "butterfly", at[0], at[1], 0.6 * (0.03 + 0.05 * open), 0.04, "#ffe14d", { way, as: "flat", in: "over", turn: 14 });
      put(p, "box", at[0], at[1], 0.006, 0.034, "#1b1f28", { way, k: 1, in: "over", turn: 14 });
      for (const s of [-1, 1]) put(p, "curve", at[0] + 0.012 * s - 0.01, at[1] + 0.045, 0.014, 0.002, "#1b1f28", { way, as: "flat", in: "over", turn: 60 * s, k: 0.4 });
      p.lookX = Math.max(-1, Math.min(1, 2.6 * at[0])) * way;
      p.lookY = Math.max(-0.6, Math.min(1.2, 4 * at[1]));
      p.turn = 0.7 * at[0] * way;
      p.eyes = 1.12;
      p.roll = landed ? 0.08 * way : 0;
    },
  },
  beeChase: {
    lasts: 4.8,
    play: (p, t, b, _near, _far, way) => {
      const path = (s: number) => [0.31 * Math.cos(4.2 * s) + 0.05 * Math.sin(9 * s), 0.08 + 0.13 * Math.sin(8.4 * s) + 0.05 * Math.sin(3 * s)] as const;
      const [x, y] = path(t);
      const [ox, oy] = path(t - 0.04);
      const right = x * way > ox * way ? 1 : -1;
      for (let i = 1; i < 8; i++) {
        const [tx, ty] = path(t - 0.07 * i - 0.05);
        put(p, "oval", tx, ty, 0.007, 0.007, "#ffffff", { way, as: "flat", solid: 0.8 - 0.09 * i, in: "over" });
      }
      const f = Math.abs(Math.cos(40 * t));
      for (const s of [-1, 1]) put(p, "oval", x * way + 0.014 * s, y + 0.036, 0.014, 0.012 + 0.014 * f, "#dff0ff", { as: "glass", in: "over", turn: -25 * s });
      put(p, "oval", x, y, 0.04, 0.029, "#ffcf2e", { way, in: "over", b: "#d89a10", turn: 20 * Math.sign(y - oy) });
      for (const n of [-0.3, 0.25]) put(p, "box", x * way + 0.04 * n, y, 0.006, 0.025, "#1b1f28", { in: "over", as: "flat", k: 0.6 });
      put(p, "oval", x * way + 0.027 * right, y + 0.006, 0.005, 0.007, "#1b1f28", { as: "flat", in: "over" });
      put(p, "cone", x * way - 0.043 * right, y, 0.005, 0.009, "#1b1f28", { in: "over", turn: 90 * right, as: "flat" });
      const swat = wave(t, 1.9);
      hand(p, "right", 0.24 + 0.08 * swat, 0.03 + 0.12 * wave(t, 1.1), 0.5 * swat, front);
      hand(p, "left", 0.24 - 0.08 * swat, 0.03 + 0.12 * wave(t, 1.1, 0.4), -0.5 * swat, front);
      p.lookX = 3 * x * way;
      p.lookY = 5 * y;
      p.turn = 0.9 * x * way;
      p.x = -0.1 * x * way;
      p.eyes = 1.18;
      p.lean = -0.15 * x * way;
    },
  },
  birdOnHead: {
    lasts: 5.6,
    play: (p, t, b, _near, _far, way) => {
      const comes = ease(t, 0.2, 1.4);
      const goes = ease(t, 4.4, 5.4);
      const sits = comes >= 1 && goes <= 0;
      p.size = 0.9;
      const [x, y] = [(-0.55 * (1 - comes) + 0.55 * goes) * way, b.half + 0.055 + 0.15 * (1 - comes) + 0.2 * goes];
      const peck = sits ? beat(t, 2, 0.2) + beat(t, 2.3, 0.2) : 0;
      const f = sits ? 0.25 : Math.abs(Math.cos(16 * t));
      const at = (dx: number, dy: number) => [x + way * dx, y + dy + 0.01 * p.y] as const;
      put(p, "leaf", ...at(-0.062, 0.006), 0.014, 0.036, "#2f8be8", { turn: 70 * way, in: "over" });
      put(p, "oval", ...at(0, 0), 0.05, 0.042, "#38b6ff", { in: "over", b: "#1a6ac0" });
      put(p, "oval", ...at(0.012, -0.012), 0.03, 0.026, "#fff1c4", { in: "over", as: "flat", solid: 0.95 });
      put(p, "oval", ...at(0.036, 0.042 - 0.03 * peck), 0.031, 0.03, "#38b6ff", { in: "over", b: "#1a6ac0" });
      put(p, "cone", ...at(0.074, 0.038 - 0.045 * peck), 0.011, 0.017, "#ffa62b", { in: "over", turn: -90 * way - 40 * peck * way });
      put(p, "oval", ...at(0.045, 0.049 - 0.03 * peck), 0.006, 0.008, "#14171d", { in: "over", as: "flat" });
      put(p, "leaf", ...at(-0.012, 0.006 + 0.03 * f), 0.02, 0.02 + 0.028 * f, "#1f7ad8", { in: "over", turn: 40 * way });
      if (sits) {
        for (const n of [-1, 1]) line(p, x + 0.012 * n, y - 0.036, x + 0.012 * n, y - 0.056, 0.0025, "#ffa62b", { in: "over", as: "flat" });
        stream(t - 2.7, 2, 0.9, (i, up, size) => put(p, "note", x + way * (0.1 + 0.07 * up), y + 0.06 + 0.07 * up, 0.024 * size, 0.034 * size, RAINBOW[(i * 2) % 6]!, { as: "flat", in: "over" }));
      }
      p.lookY = sits ? 1.5 : 1;
      p.lookX = sits ? 0.2 * way : 2.4 * x;
      p.nod = sits ? 0.02 : -0.08;
      p.turn = sits ? 0 : 0.6 * x;
      p.eyes = 1.12 + 0.1 * peck;
      if (sits) p.y = -0.008 * peck;
    },
  },
  waterPlant: {
    lasts: 5.6,
    play: (p, t, b, near, far, way) => {
      const pours = during(t, 0.7, 3);
      const grows = ease(t, 1.2, 3.6);
      const [x, y] = [-0.25, chest(b) - 0.12];
      const top = y + 0.06 + 0.24 * grows;
      hand(p, far, 0.24, y - 0.05, 0.35, { ...front, curl: 0.4 });
      put(p, "tube", x, y + 0.05 + 0.12 * grows, 0.0075, 0.12 * grows, "#3fae4a", { way, k: 0.12 * wave(t, 0.4), in: "over" });
      for (const [n, s] of [[0.35, 1], [0.6, -1]] as const) if (grows > n) put(p, "leaf", x + 0.035 * s, y + 0.05 + 0.24 * n * grows, 0.017 * (grows - n) * 2, 0.045 * (grows - n) * 2, "#5fd06a", { way, turn: -58 * s, in: "over", b: "#2a8a3a" });
      if (grows > 0.7) {
        const f = (grows - 0.7) / 0.3;
        put(p, "flower", x, top, 0.062 * f, 0.062 * f, "#ff7ab8", { way, k: 7, in: "over", turn: 8 * wave(t, 0.4), b: "#d83a8a" });
        put(p, "oval", x, top, 0.023 * f, 0.023 * f, "#ffe14d", { way, in: "over" });
      }
      put(p, "cone", x, y - 0.01, 0.07, 0.06, "#e0763a", { way, turn: 180, k: 0.72, in: "over", b: "#9a4018" });
      put(p, "box", x, y + 0.048, 0.076, 0.016, "#f08a4a", { way, k: 0.4, in: "over" });
      const tip = pours ? 1 : 0;
      const pours_ = ease(t, 0.5, 0.8) - ease(t, 2.9, 3.2);
      const [cx, cy] = [0.02, chest(b) + 0.045 + 0.008 * wave(t, 1.4) * tip];
      const a = (26 * pours_ * Math.PI) / 180;
      const at = (dx: number, dy: number) => [cx + dx * Math.cos(a) - dy * Math.sin(a), cy + dx * Math.sin(a) + dy * Math.cos(a)] as const;
      hand(p, near, 0.13, cy + 0.045, 0.75, grip);
      put(p, "ring", ...at(0.055, 0.008), 0.045, 0.042, "#1f8ae0", { way, k: 0.2, turn: 26 * pours_, b: "#0f4a90" });
      line(p, ...at(-0.03, -0.03), ...at(-0.125, 0.045), 0.0105, "#1f8ae0", { way, in: "over", b: "#0f4a90" });
      put(p, "oval", ...at(-0.13, 0.05), 0.012, 0.026, "#7ad8ff", { way, in: "over", turn: 38 + 26 * pours_ });
      put(p, "box", ...at(0, 0), 0.058, 0.048, "#38b6ff", { way, in: "over", k: 0.3, turn: 26 * pours_, b: "#1a6ac0" });
      put(p, "box", ...at(0, 0), 0.058, 0.008, "#ffffff", { way, in: "over", as: "flat", turn: 26 * pours_, solid: 0.8 });
      if (pours) for (let i = 0; i < 9; i++) {
        const u = (t * 2.2 + i / 9) % 1;
        put(p, "drop", -0.155 - 0.07 * u - 0.016 * ((i % 3) - 1), cy - 0.02 - (cy - y - 0.08) * u * u, 0.007, 0.015, "#9adcff", { way, as: "flat", in: "over" });
      }
      p.lookX = -0.8 * way;
      p.lookY = -0.6 + 0.9 * grows;
      p.turn = -0.2 * way;
      p.nod = 0.1 - 0.12 * grows;
      if (t > 3.6) hearts(p, t - 3.6, x * way, 0.12, 3, 0.05);
      p.eyes = 1 + 0.14 * grows;
    },
  },
  smellFlower: {
    lasts: 4.8,
    play: (p, t, b, near, _far, way) => {
      const sniff = ease(t, 0.8, 1.4) - ease(t, 3, 3.5);
      hand(p, near, 0.2 - 0.06 * sniff, -0.24 + 0.04 * sniff, 0.35, grip);
      put(p, "tube", 0, 0.05, 0.006, 0.085, "#3fae4a", { on: near, k: 0.15 });
      put(p, "leaf", 0.03, 0.05, 0.012, 0.032, "#5fd06a", { on: near, turn: -55, b: "#2a8a3a" });
      put(p, "flower", 0.01, 0.15, 0.062, 0.062, "#ffffff", { on: near, k: 9, in: "over", b: "#d8e4f4", turn: 8 * wave(t, 0.5) });
      put(p, "oval", 0.01, 0.15, 0.024, 0.024, "#ffcf2e", { on: near, in: "over", b: "#e08a10" });
      if (sniff > 0.5) for (const n of [0, 1]) put(p, "wave", 0.1 * way - 0.03 * way * n, -0.02 + 0.045 * n, 0.03, 0.009, "#ffd8ec", { k: 3, as: "flat", solid: 0.8, in: "over", turn: 60 * way });
      stream(t, 4, 2.4, (i, u, size) => put(p, "leaf", way * (0.16 + 0.3 * u) + 0.03 * Math.sin(8 * u + i), -0.06 - 0.3 * u, 0.012 * size, 0.022 * size, i % 2 ? "#ffd0e4" : "#ffffff", { in: "over", turn: 200 * u + 60 * i }));
      p.nod = 0.13 * sniff;
      p.turn = 0.12 * way;
      p.tall = 0.045 * sniff;
      p.roll = 0.08 * way;
      shut(p, sniff > 0.4 ? 0.03 : 1);
      if (t > 3.3) hearts(p, t - 3.3, 0, 0.14, 3, 0.1);
    },
  },
  fishing: {
    lasts: 5.8,
    play: (p, t, b, near, _far, way) => {
      const bites = during(t, 2, 2.8);
      const out = clamp01((t - 2.9) / 1.1);
      const pulled = t > 2.8;
      p.size = 0.86;
      hand(p, near, 0.24, pulled ? -0.08 : -0.15, 0.1, grip);
      const bend = bites ? 0.05 + 0.02 * wave(t, 6) : 0;
      const up = ease(t, 2.8, 3.1);
      const [tipX, tipY] = [0.46 - 0.06 * up, 0.12 - bend + 0.12 * up];
      const [hx, hy] = [0.24, -0.15 + 0.07 * up];
      const [mx, my] = [(hx + tipX) / 2 - 0.02, (hy + tipY) / 2 + 0.03 + 0.4 * bend];
      line(p, hx - 0.045, hy - 0.09, mx, my, 0.0085, "#b8702e", { way, in: "over", b: "#6a3a10" });
      line(p, mx, my, tipX, tipY, 0.0055, "#d89a52", { way, in: "over", b: "#8a5420" });
      put(p, "oval", hx + 0.01, hy - 0.015, 0.016, 0.016, "#dfe6ee", { way, in: "over", as: "metal", b: "#5a6a80" });
      const floatY = -0.55 + 0.012 * wave(t, 0.8) - (bites ? 0.035 + 0.02 * wave(t, 5) : 0);
      const fish = { x: 0.46 - 0.42 * out, y: -0.56 + 1.3 * out - 0.5 * out * out };
      line(p, tipX, tipY, pulled ? fish.x : tipX, pulled ? fish.y + 0.03 : floatY, 0.0022, "#ffffff", { way, as: "flat", in: "over", solid: 0.8 });
      if (!pulled) {
        put(p, "oval", tipX, floatY, 0.025, 0.03, "#ff5a5f", { way, in: "over" });
        put(p, "oval", tipX, floatY - 0.012, 0.024, 0.016, "#ffffff", { way, in: "over" });
      } else if (t < 5.3) {
        const flap = 14 * wave(t, 5);
        const a = 60 * (1 - out) + flap;
        const [c, s] = [Math.cos((a * Math.PI) / 180), Math.sin((a * Math.PI) / 180)];
        put(p, "cone", fish.x - 0.085 * c, fish.y - 0.085 * s, 0.042, 0.034, "#ff8a2a", { way, in: "over", turn: a - 90 + 2 * flap, k: 0.1 });
        put(p, "oval", fish.x, fish.y, 0.073, 0.044, "#ffa62b", { way, in: "over", turn: a, b: "#e0601a" });
        for (const n of [-0.2, 0.15]) put(p, "box", fish.x + 0.073 * n * c, fish.y + 0.073 * n * s, 0.006, 0.034, "#ffffff", { way, in: "over", turn: a, as: "flat", solid: 0.7, k: 1 });
        put(p, "oval", fish.x + 0.042 * c, fish.y + 0.042 * s + 0.01, 0.0105, 0.0105, "#14171d", { way, in: "over", as: "flat" });
      }
      for (let i = 0; i < 5; i++) put(p, "oval", 0.26 + 0.085 * i + 0.012 * wave(t, 0.4, i * 0.3), -0.63 + 0.012 * wave(t, 0.7, i * 0.21), 0.07, 0.1, i % 2 ? "#2f9be8" : "#38b6ff", { way, on: "space", in: "over", b: "#0f5fb0" });
      burst(t, 2.85, 9, 0.8, (i, dx, dy, u, size) => put(p, "drop", 0.4 * way + dx * 0.12 * u, -0.5 + 0.16 * Math.abs(dy) * u, 0.01 * size, 0.018 * size, "#bfe8ff", { on: "space", in: "over", as: "flat", turn: -40 * dx }));
      p.turn = 0.25 * way * (1 - out);
      p.lookX = pulled ? 2 * fish.x * way : 0.9 * way;
      p.lookY = pulled ? 3 * fish.y : -0.8;
      p.eyes = bites || pulled ? 1.18 : 1;
      p.lean = pulled ? -0.08 * way : 0.04 * way;
      p.y = 0.03 * beat(t, 2.8, 0.5);
    },
  },
  fishBowl: {
    lasts: 5,
    play: (p, t, b) => {
      const y = chest(b) - 0.06;
      put(p, "oval", 0, y, 0.135, 0.125, "#38b6ff", { as: "flat", solid: 0.5 });
      put(p, "dome", 0, y - 0.085, 0.09, 0.02, "#f0c890", { b: "#c89a5a" });
      put(p, "tube", -0.06, y - 0.04, 0.007, 0.045, "#3ddc84", { k: 0.3 * wave(t, 0.5) });
      put(p, "tube", -0.045, y - 0.05, 0.007, 0.032, "#2aa866", { k: 0.3 * wave(t, 0.5, 0.2) });
      const a = 1.9 * t;
      const s = Math.cos(a) > 0 ? 1 : -1;
      const turn = Math.max(0.25, Math.abs(Math.cos(a)));
      const [fx, fy] = [0.065 * Math.sin(a), y + 0.02 * Math.sin(2.3 * t)];
      put(p, "cone", fx - 0.045 * s * turn, fy, 0.024, 0.02 * turn, "#ff7a1a", { turn: -90 * s, k: 0.1 });
      put(p, "oval", fx, fy, 0.038 * turn, 0.025, "#ffa62b", { b: "#e0601a" });
      put(p, "oval", fx + 0.02 * s * turn, fy + 0.006, 0.0055, 0.0065, "#14171d", { as: "flat" });
      stream(t, 4, 1.5, (i, up, size) => put(p, "oval", fx * 0.6 + 0.02 * Math.sin(9 * up + i), y - 0.02 + 0.1 * up, 0.007 * size, 0.007 * size, "#ffffff", { as: "glass" }));
      put(p, "oval", 0, y + 0.088, 0.09, 0.012, "#bfe8ff", { as: "flat", solid: 0.8 });
      put(p, "oval", 0, y, 0.14, 0.13, "#e8f6ff", { as: "glass", b: "#ffffff" });
      put(p, "ring", 0, y + 0.118, 0.085, 0.016, "#ffffff", { k: 0.25, solid: 0.9 });
      both(p, 0.15, y - 0.03, 0.55, { ...front, curl: 0.15 });
      p.nod = 0.2;
      p.lookX = 9 * fx;
      p.lookY = -0.9;
      p.turn = 1.2 * fx;
      p.eyes = 1.1;
    },
  },
  kite: {
    lasts: 5.4,
    play: (p, t, b, near, _far, way) => {
      p.size = 0.82;
      // Everything here goes with the figure, so the string ends in its hand.
      const [x, y] = [0.1 + 0.09 * Math.sin(1.7 * t), b.half + 0.21 + 0.025 * Math.sin(2.6 * t)];
      const tip = 22 + 12 * Math.sin(1.7 * t + 0.6);
      const [hx, hy] = [0.31, -0.1 + 0.02 * wave(t, 0.8)];
      hand(p, near, hx, hy, 0.15, grip);
      const [mx, my] = [Math.max((x + hx) / 2 + 0.04, b.wide + 0.05), (y + hy) / 2 - 0.02];
      line(p, hx - 0.005, hy, mx, my, 0.0028, "#ffffff", { way, as: "flat", in: "over", solid: 0.9 });
      line(p, mx, my, x, y - 0.02, 0.0028, "#ffffff", { way, as: "flat", in: "over", solid: 0.9 });
      put(p, "gem", x, y, 0.086, 0.112, "#ff5a5f", { way, k: 4, turn: tip, in: "over", b: "#c8283a" });
      const [c, s] = [Math.cos((tip * Math.PI) / 180), Math.sin((tip * Math.PI) / 180)];
      line(p, x - s * 0.108, y + c * 0.108, x + s * 0.108, y - c * 0.108, 0.0036, "#ffe14d", { way, in: "over", as: "flat" });
      line(p, x - c * 0.08, y - s * 0.08, x + c * 0.08, y + s * 0.08, 0.0036, "#ffe14d", { way, in: "over", as: "flat" });
      // The wind takes its tail along.
      for (let i = 1; i < 7; i++) put(p, "box", x + s * 0.112 - 0.05 * i, y - c * 0.112 + 0.016 * Math.sin(6 * t - 0.9 * i) + 0.006 * i, 0.01, 0.023, RAINBOW[i % 6]!, { way, turn: 26 * Math.sin(6 * t - 0.9 * i), k: 0.4, as: "flat", in: "over" });
      stream(t, 3, 1.4, (i, u, size) => put(p, "wave", 0.5 - 1.0 * u, 0.3 - 0.2 * (i % 3), 0.07 * size, 0.012, "#ffffff", { way, on: "space", k: 2, as: "flat", solid: 0.4, in: "back" }));
      p.lookX = 3 * x * way;
      p.lookY = 1.3;
      p.nod = -0.12;
      p.turn = 0.9 * x * way;
      p.lean = 0.03 * way + 0.02 * wave(t, 0.4);
    },
  },
  dandelion: {
    lasts: 4.6,
    play: (p, t, b, near, _far, way) => {
      const blow = during(t, 1.3, 2.4);
      const gone = clamp01((t - 1.4) / 0.9);
      hand(p, near, 0.24, -0.27, 0.2, grip);
      put(p, "tube", 0, 0.07, 0.005, 0.09, "#5fb04a", { on: near, k: -0.1, upright: true });
      put(p, "oval", -0.005, 0.17, 0.016, 0.016, "#c8a86a", { on: near, upright: true, in: "over" });
      for (let i = 0; i < 16; i++) {
        const a = (i / 16) * 2 * Math.PI;
        const r = i % 2 ? 0.05 : 0.034;
        const go = clamp01((gone * 1.6 - chance(i)) / 0.6);
        const fly = go ? Math.max(0, t - 1.4 - 0.56 * chance(i)) : 0;
        const [x, y] = [0.235 + Math.cos(a) * r + 0.34 * fly * (0.7 + 0.6 * chance(i + 5)), -0.1 + Math.sin(a) * r + 0.16 * fly + 0.03 * Math.sin(5 * fly + i)];
        if (x < 0.6) put(p, "flake", x, y, 0.021, 0.021, "#ffffff", { way, as: "flat", in: "over", turn: 80 * fly + 20 * i, solid: 0.95 });
      }
      if (blow) for (const n of [0, 1, 2]) put(p, "wave", 0.13 + 0.03 * n, -0.075 - 0.02 * (n - 1), 0.035, 0.007, "#ffffff", { way, k: 2, as: "flat", solid: 0.7, in: "over", turn: -6 });
      p.nod = blow ? 0.12 : during(t, 0.7, 1.3) ? -0.1 : 0;
      p.tall = during(t, 0.7, 1.3) ? 0.05 : 0;
      p.turn = 0.28 * way;
      p.lookX = 0.8 * way;
      p.lookY = t > 2 ? 0.7 : -0.3;
      shut(p, blow ? 0.3 : 1);
      p.eyes = t > 2.4 ? 1.12 : 1;
    },
  },

  // Tricks with its body.
  pirouette: {
    lasts: 3.4,
    play: (p, t, b) => {
      const u = ease(t, 0.5, 2.5);
      p.spin = 6 * Math.PI * u;
      const up = during(t, 0.4, 2.6);
      p.tall = up ? 0.07 : -0.04;
      p.y = up ? 0.03 : -0.01;
      if (up) both(p, 0.12, 0.2, 0.35, { front: 0 });
      else both(p, beside(b) + 0.07, -0.13, -0.6);
      for (let i = 0; i < 8; i++) {
        const a = 7 * t + (i * Math.PI) / 4;
        const near_ = Math.sin(a) < 0;
        if (up) put(p, "sparkle", 0.36 * Math.cos(a), -0.52 + 0.1 * i + 0.05 * Math.sin(a), 0.024, 0.024, i % 2 ? "#ffd84d" : "#ff9ae0", { as: "flat", on: "space", in: near_ ? "over" : "back" });
      }
      shut(p, up ? 0.1 : 1);
    },
  },
  somersault: {
    lasts: 3.4,
    play: (p, t, b, _near, _far, way) => {
      const turns = ease(t, 0.7, 1.9);
      const air = clamp01((t - 0.65) / 1.25);
      const high = 4 * air * (1 - air);
      p.flip = 2 * Math.PI * turns * way;
      p.size = 0.7;
      p.y = 0.03 + 0.08 * high - 0.05 * beat(t, 0.25, 0.4);
      p.tall = -0.11 * beat(t, 0.25, 0.45) - 0.12 * beat(t, 1.88, 0.35) + 0.05 * high;
      if (high > 0) both(p, 0.17, -0.2, 0.7, { ...front, curl: 0.8 });
      else both(p, beside(b) + 0.05, t > 2 ? 0.08 : -0.15, t > 2 ? 0 : -0.5);
      for (const n of [-2, -1, 1, 2]) {
        const u = clamp01((t - 1.92) / 0.6);
        if (u > 0 && u < 1) put(p, "cloud", 0.1 * n * (1 + 1.2 * u), -0.6 + 0.03 * u, 0.055 * (1 - u * 0.5), 0.034 * (1 - u * 0.5), "#e8eef6", { on: "space", in: "over", as: "flat", solid: 0.8 * (1 - u) });
      }
      if (during(t, 0.8, 1.8)) for (const n of [0, 1, 2]) put(p, "arc", 0, -0.12, 0.34 - 0.05 * n, 0.004, "#ffffff", { on: "space", k: 0.5, as: "flat", solid: 0.5, in: "back", turn: -way * ((turns * 360) - 60 - 120 * n) });
      if (t > 2.1) p.eyes = 1.12;
      stars(p, t, 2, 0, 0.0, 9, 0.34);
    },
  },
  hangDown: {
    lasts: 5.6,
    play: (p, t, b, near, _far, way) => {
      // Down and out of sight, and there it hangs from the top.
      const hidden = during(t, 0.6, 0.95) || during(t, 4.75, 5.1);
      const hangs = during(t, 0.75, 4.95);
      if (hangs) {
        const there = ease(t, 0.95, 1.5) - ease(t, 4.2, 4.75);
        p.size = 0.85;
        p.flip = Math.PI + 0.13 * wave(t, 0.4) * there;
        p.y = 0.75 - 0.52 * there;
        p.x = 0.05 * wave(t, 0.4) * there;
        if (during(t, 1.7, 3.9)) hand(p, near, b.wide + 0.13, 0.03, 0.4 * wave(t, 1.7), front);
        p.roll = 0.08 * way;
        p.eyes = 1.14;
        for (const x of [-0.13, 0.13]) line(p, x, 0.2, x, 0.5, 0.008, "#c89a64", { on: "space", in: "back" });
      } else p.y = t < 0.75 ? -0.95 * ease(t, 0.1, 0.55) : -0.95 * (1 - ease(t, 5.05, 5.35));
      p.cut = hidden ? 1 : 0;
    },
  },
  duckAndPop: {
    lasts: 6,
    play: (p, t, b, _near, _far, way) => {
      // It hides below, looks round with a periscope, and is back somewhere else.
      const pop = (from: number, to: number) => ease(t, from, from + 0.25) - ease(t, to - 0.2, to);
      const at = [pop(3, 3.7), pop(3.9, 4.6), ease(t, 4.8, 5.05)];
      const up = 1 - ease(t, 0.2, 0.6) + at[0]! + at[1]! + at[2]!;
      p.y = -0.95 * (1 - clamp01(up));
      p.x = t < 0.9 ? 0 : t < 3.8 ? 0.24 * way : t < 4.7 ? -0.24 * way : 0;
      p.lean = t < 0.9 ? 0 : t < 3.8 ? -0.14 * way : t < 4.7 ? 0.14 * way : 0;
      p.cut = up < 0.03 ? 1 : 0;
      const scope = ease(t, 0.9, 1.3) - ease(t, 2.6, 2.9);
      if (scope > 0.01) {
        const s = Math.sin(2.6 * (t - 1.2)) > 0 ? 1 : -1;
        const x = -0.05 * way;
        const y = -0.75 + 0.36 * scope;
        put(p, "box", x, y, 0.036, 0.24, "#6a7a94", { on: "space", in: "over", k: 0.5, as: "metal", b: "#2a3448" });
        put(p, "box", x + 0.035 * s, y + 0.235, 0.075, 0.042, "#6a7a94", { on: "space", in: "over", k: 0.6, as: "metal", b: "#2a3448" });
        put(p, "oval", x + 0.11 * s, y + 0.235, 0.016, 0.037, "#9ae4ff", { on: "space", in: "over", b: "#2f8be8" });
        const blink = t % 1.1 < 0.12 ? 0.15 : 1;
        put(p, "oval", x + 0.113 * s, y + 0.235, 0.007, 0.015 * blink, "#14171d", { on: "space", in: "over", as: "flat" });
      }
      if (at[0]! > 0.3 || at[1]! > 0.3) p.eyes = 1.25;
      if (at[2]! > 0.5) {
        both(p, b.wide + 0.12, 0.03, -0.2);
        stars(p, t, 4.95, 0, 0.02, 10, 0.36);
      }
    },
  },
  jelly: {
    lasts: 3.8,
    play: (p, t, b, near, _far, way) => {
      // It pokes itself, and wobbles.
      const u = t - 0.95;
      const swing = u > 0 ? Math.exp(-1.35 * u) : 0;
      if (t < 1.25) hand(p, near, b.shoulderX + 0.16 - 0.13 * beat(t, 0.6, 0.6), chest(b) - 0.02, 1.1, { ...front, ...pointing });
      p.tall = 0.26 * swing * Math.sin(17 * u);
      p.lean = -0.14 * swing * Math.sin(12 * u) * way;
      p.roll = 0.3 * swing * Math.sin(12 * u - 0.7) * way;
      p.turn = 0.2 * swing * Math.sin(9 * u);
      if (u > 0 && u < 1.6) for (const s of [-1, 1]) for (const n of [0, 1]) put(p, "arc", s * (0.34 + 0.06 * n + 0.03 * Math.sin(17 * u)), -0.2, 0.09, 0.006, "#ffffff", { k: 0.7, turn: -90 * s, as: "flat", solid: 0.7 * swing, in: "back" });
      p.eyes = u > 0 && u < 1.6 ? 1.2 : 1;
      p.lookY = t < 0.95 ? -0.8 : 0;
      p.lookX = t < 0.95 ? 0.6 * way : 0;
    },
  },
  superhero: {
    lasts: 5,
    play: (p, t, b, near, far, way) => {
      const fly = ease(t, 0.7, 1.3) - ease(t, 4.2, 4.8);
      p.size = 1 - 0.2 * fly;
      p.lean = 0.42 * fly * way;
      p.x = -0.05 * fly * way + 0.02 * wave(t, 0.5) * fly;
      p.y = 0.09 * fly + 0.02 * wave(t, 0.7) * fly;
      const f = 0.12 * wave(t, 1.8);
      put(p, "cone", -0.12 * way, -0.42, 0.27 + 0.02 * wave(t, 2.2), 0.28, "#e8303a", { k: 0.3, turn: -12 * way + 60 * f, b: "#8a0f1c", in: "back" });
      put(p, "cone", -0.2 * way, -0.45, 0.13, 0.26, "#ff5a5f", { k: 0.3, turn: -20 * way + 80 * f, b: "#c8283a", in: "back" });
      for (const s of [-1, 1]) put(p, "leaf", 0.075 * s, b.top - 0.02, 0.024, 0.085, "#ff5a5f", { turn: 68 * s, b: "#c8283a" });
      put(p, "gem", 0, chest(b) - 0.045, 0.06, 0.056, "#ffe14d", { k: 5, turn: 180, b: "#d89a10" });
      put(p, "bolt", 0, chest(b) - 0.045, 0.02, 0.037, "#e8303a", { as: "flat" });
      if (fly > 0.2) hand(p, near, b.wide + 0.06, 0.2, -0.1, { curl: 1, front: 1 });
      else hand(p, near, b.shoulderX + 0.06, chest(b) - 0.09, 1.2, { ...front, curl: 0.8 });
      hand(p, far, b.shoulderX + 0.06, chest(b) - 0.09, 1.2, { ...front, curl: 0.8 });
      if (fly > 0.3) {
        for (let i = 0; i < 6; i++) {
          const u = (1.5 * t + chance(i)) % 1;
          const q = 0.55 - 1.2 * u;
          put(p, "box", way * (q * 0.45 + 0.2 * (chance(i + 9) - 0.5) * 4 - 0.02), q * 0.95 - 0.15, 0.0035, 0.07, "#ffffff", { on: "space", k: 1, turn: -25 * way, as: "flat", solid: 0.6, in: i % 3 ? "back" : "over" });
        }
        for (let i = 0; i < 3; i++) {
          const u = (0.45 * t + i / 3) % 1;
          put(p, "cloud", way * (0.5 - 0.55 * u - 0.35 * (i % 2)), 0.45 - 1.15 * u, 0.13, 0.065, "#f2f7ff", { on: "space", in: "back", b: "#b8cbe4", solid: 0.9 });
        }
      }
      p.nod = -0.12 * fly;
      p.tall = 0.04;
      shut(p, 0.75);
    },
  },
  grow: {
    lasts: 5.4,
    play: (p, t, b) => {
      const small = ease(t, 0.3, 0.8) * (t < 2.5 ? 1 : 0);
      const big = (t > 2.5 ? ease(t, 2.5, 3.1) : 0) - ease(t, 4.4, 4.9);
      p.size = 1 - 0.68 * small + 0.42 * big;
      if (small > 0.9) {
        p.y = 0.05 * Math.abs(wave(t, 1.6));
        p.x = 0.16 * wave(t, 0.62, 0.13);
        p.lookY = 1.2;
        p.eyes = 1.25;
        both(p, b.wide + 0.12, 0.06 + 0.04 * wave(t, 3), 0);
      }
      if (big > 0) {
        p.y = -0.16 * big;
        p.nod = 0.1 * big;
        p.x = 0.006 * wave(t, 7) * (t < 3.3 ? 1 : 0);
        shut(p, 0.7);
        if (t > 3.2 && t < 4.4) both(p, 0.24, -0.16, 0.25, { ...front, curl: 1 });
      }
      for (const at of [0.35, 2.5]) burst(t, at, 10, 0.7, (i, dx, dy, u, size) => put(p, "cloud", dx * 0.34 * u, -0.3 + dy * 0.24 * u, 0.055 * size, 0.04 * size, i % 2 ? "#ffffff" : "#d8c8ff", { on: "space", in: "over", as: "flat", solid: 0.85, turn: 30 * i }));
    },
  },

  // Moods.
  inLove: {
    lasts: 4.6,
    play: (p, t, b) => {
      const y = chest(b) + 0.02;
      const pump = 1 + 0.16 * Math.max(0, wave(t, 1.3));
      put(p, "oval", 0, y, 0.2, 0.2, "#ff5a8a", { as: "aura", b: "#ffd0e0", solid: 0.7 });
      put(p, "heart", 0, y, 0.072 * pump, 0.072 * pump, "#ff3355", { b: "#b01038", in: "over" });
      put(p, "oval", -0.028 * pump, y + 0.028 * pump, 0.016, 0.01, "#ffffff", { as: "flat", solid: 0.8, in: "over", turn: 35 });
      both(p, 0.11 + 0.012 * pump, y - 0.03, 0.75, { ...front, curl: 0.2 });
      hearts(p, t, 0, 0.02, 6, 0.36);
      for (const s of [-1, 1]) put(p, "oval", 0.66 * s, -0.3, 0.03, 0.019, "#ff5a8a", { on: "head", in: "face", as: "flat", solid: 0.65 });
      p.roll = 0.14 * wave(t, 0.42);
      p.lean = 0.05 * wave(t, 0.42);
      shut(p, during(t, 1.2, 3.6) ? 0.03 : 1);
      p.eyes = 1.1;
    },
  },
  laugh: {
    lasts: 4,
    play: (p, t, b, near, far, way) => {
      const ha = Math.abs(wave(t, 2.6));
      hand(p, near, 0.06, chest(b) - 0.05, 1.1, front);
      hand(p, far, beside(b) - 0.02, -0.19 + 0.06 * wave(t, 2.6), 0.2, { curl: 0.9 });
      p.y = 0.02 * ha - 0.01;
      p.nod = -0.2 + 0.09 * ha;
      p.roll = 0.1 * wave(t, 0.7) * way;
      p.tall = 0.025 * ha;
      shut(p, 0.02);
      stream(t, 6, 0.9, (i, u, size) => {
        const s = i % 2 ? 1 : -1;
        put(p, "drop", s * (b.eyeX + 0.05 + 0.22 * u), b.eyeY + 0.02 + 0.34 * u - 0.5 * u * u, 0.013 * size, 0.023 * size, "#7fd4ff", { b: "#2f9be8", in: "over", turn: -s * (50 + 50 * u) });
      });
      for (const s of [-1, 1]) for (const n of [-1, 0, 1]) line(p, s * (b.wide + 0.09), 0.03 + 0.05 * n, s * (b.wide + 0.12 + 0.025 * ha), 0.03 + 0.075 * n, 0.0045, "#ffe14d", { as: "flat", in: "over" });
    },
  },
  sneeze: {
    lasts: 4.4,
    play: (p, t, b, near, _far, way) => {
      const builds = ease(t, 0.3, 1.6) * (t < 1.75 ? 1 : 0);
      const out = beat(t, 1.75, 0.55);
      p.nod = -0.3 * builds + 0.42 * out;
      p.tall = 0.09 * builds - 0.09 * out;
      p.y = -0.03 * out;
      p.x = 0.004 * wave(t, 8) * builds;
      shut(p, t < 0.6 ? 0.7 : t < 2.4 ? 0.02 : 0.6);
      if (during(t, 0.7, 1.7)) hand(p, near, 0.07, -b.half * 0.45, 0.85, { ...front, ...pointing });
      burst(t, 1.8, 18, 1, (i, dx, dy, u, size) => put(p, i % 3 ? "oval" : "cloud", dx * 0.4 * u, -0.1 + dy * 0.24 * u - 0.05 * u, (i % 3 ? 0.012 : 0.055) * size, (i % 3 ? 0.012 : 0.04) * size, i % 3 ? "#9adcff" : "#ffffff", { as: "flat", in: "over", solid: 0.85 }));
      if (t > 2.6) {
        hand(p, near, 0.05 + 0.02 * wave(t, 2.5), -b.half * 0.5, 0.7, { ...front, curl: 0.6 });
        put(p, "box", -0.03, 0.025, 0.05, 0.045, "#ffffff", { on: near, in: "over", k: 0.3, turn: 14 + 10 * wave(t, 2.5), b: "#d0dcea" });
        put(p, "cone", -0.07, -0.02, 0.03, 0.036, "#ffffff", { on: near, in: "over", turn: 200, b: "#c0cede" });
        put(p, "oval", 0, -0.22, 0.036, 0.03, "#ff6a7a", { on: "head", in: "face", as: "flat", solid: 0.7 });
      }
      p.roll = t > 2.6 ? 0.08 * way : 0;
    },
  },
  hiccup: {
    lasts: 4.2,
    play: (p, t, b, near) => {
      for (const at of [0.5, 1.5, 2.15, 3.1]) {
        const u = beat(t, at, 0.3);
        p.y += 0.075 * u;
        p.tall += 0.1 * u;
        if (u) p.eyes = 1.32;
        const v = clamp01((t - at - 0.05) / 0.75);
        if (v > 0 && v < 1) {
          if (v < 0.75) put(p, "oval", 0.05 + 0.14 * v, -0.03 + 0.34 * v, 0.02 + 0.035 * v, 0.02 + 0.035 * v, "#d8f0ff", { as: "glass", b: "#ffffff", in: "over" });
          else for (let i = 0; i < 6; i++) line(p, 0.155 + 0.04 * Math.cos(i * 1.05), 0.225 + 0.04 * Math.sin(i * 1.05), 0.155 + 0.065 * Math.cos(i * 1.05), 0.225 + 0.065 * Math.sin(i * 1.05), 0.0035, "#ffffff", { as: "flat", in: "over" });
        }
      }
      if (during(t, 0.75, 1.45) || during(t, 2.45, 3.05) || t > 3.45) hand(p, near, 0.02, -b.half * 0.5, 0.85, { ...front, curl: 0.2 });
      p.lookX = 0.7 * wave(t, 0.35);
    },
  },
  shiver: {
    lasts: 4.6,
    play: (p, t, b) => {
      p.x = 0.008 * wave(t, 9);
      p.roll = 0.03 * wave(t, 8, 0.2);
      p.tall = -0.05;
      p.nod = 0.1;
      hand(p, "left", -0.05, chest(b) + 0.01, 1.25, { ...front, curl: 0.35 });
      hand(p, "right", -0.05, chest(b) - 0.035, 1.25, { ...front, curl: 0.35 });
      for (let i = 0; i < 14; i++) {
        const u = (0.3 * t * (0.8 + 0.4 * chance(i)) + chance(i + 20)) % 1;
        put(p, "flake", -0.5 + (i + 0.5) / 14 + 0.05 * Math.sin(3 * t + i), 0.42 - 1.1 * u, 0.02 + 0.014 * chance(i + 3), 0.02 + 0.014 * chance(i + 3), "#dff2ff", { on: "space", as: "flat", turn: 60 * t + 40 * i, in: i % 3 ? "back" : "over" });
      }
      for (const at of [0.7, 2, 3.3]) {
        const u = clamp01((t - at) / 1);
        if (u > 0 && u < 1) for (const n of [0, 1]) put(p, "cloud", 0.08 + (0.16 + 0.07 * n) * u, -0.08 + 0.05 * u + 0.03 * n, 0.045 + 0.04 * u, 0.03 + 0.028 * u, "#ffffff", { as: "flat", solid: 0.65 * (1 - u), in: "over" });
      }
      for (const [x, h] of [[-0.45, 0.032], [-0.15, 0.022], [0.2, 0.036], [0.5, 0.024]] as const) put(p, "cone", x, -0.93 - 3 * h, 0.011, h, "#c8ecff", { on: "head", turn: 180, as: "glass", b: "#ffffff" });
      p.lookX = 0.5 * wave(t, 0.4);
      shut(p, 0.7);
    },
  },
  tooHot: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const [x, y] = [-0.4, 0.27];
      put(p, "oval", x, y, 0.3, 0.3, "#ff9a1a", { way, on: "space", as: "aura", b: "#ffe88a", solid: 0.8, in: "back" });
      for (let i = 0; i < 10; i++) {
        const a = 0.6 * t + (i * Math.PI) / 5;
        put(p, "cone", x + 0.115 * Math.cos(a), y + 0.115 * Math.sin(a), 0.016, 0.026 + 0.006 * wave(t, 1.2, i / 10), "#ffb52e", { way, on: "space", turn: (a * 180) / Math.PI - 90, as: "flat", in: "back" });
      }
      put(p, "oval", x, y, 0.075, 0.075, "#ffd84d", { way, on: "space", b: "#ff9a1a", in: "back" });
      const f = wave(t, 2.4);
      hand(p, near, 0.29, -0.12, 0.35 + 0.25 * f, grip);
      put(p, "box", 0, 0.05, 0.007, 0.05, "#a8622a", { on: near, k: 1 });
      put(p, "dome", 0, 0.14, 0.1, 0.05, "#ff7ab8", { on: near, b: "#d83a8a", in: "over" });
      for (const n of [-2, -1, 0, 1, 2]) line(p, 0, 0.092, 0.036 * n, 0.175 - 0.008 * n * n, 0.0022, "#ffffff", { on: near, as: "flat", in: "over" });
      for (const n of [0, 1]) put(p, "wave", way * (0.2 - 0.03 * n), 0.02 + 0.06 * n, 0.03, 0.009, "#dff2ff", { k: 2, as: "flat", solid: 0.6, in: "over" });
      sweat(p, t, b);
      for (const s of [-1, 1]) put(p, "oval", 0.66 * s, -0.28, 0.034, 0.022, "#ff4a4a", { on: "head", in: "face", as: "flat", solid: 0.6 });
      put(p, "oval", 0.03, -0.62, 0.02, 0.026 + 0.004 * wave(t, 2.4), "#ff6a88", { on: "head", b: "#d83a5a" });
      p.tall = -0.05 + 0.015 * wave(t, 1.2);
      p.roll = -0.1 * way;
      p.nod = 0.06;
      shut(p, 0.45);
    },
  },
  countSheep: {
    lasts: 6.4,
    play: (p, t, b) => {
      const sleepy = clamp01(t / 5);
      p.size = 0.72;
      p.nod = 0.26 * sleepy;
      p.roll = 0.14 * sleepy;
      p.y = -0.02 * sleepy;
      shut(p, t > 4.6 ? 0.02 : 0.85 - 0.6 * sleepy);
      p.lookY = 1;
      for (const s of [-1, 1]) put(p, "box", 0.05 * s, 0.05, 0.007, 0.055, "#c89a64", { on: "space", k: 0.6, in: "over" });
      for (const n of [0, 1]) put(p, "box", 0, 0.035 + 0.035 * n, 0.085, 0.007, "#e0b87a", { on: "space", k: 0.6, in: "over" });
      for (let i = 0; i < 4; i++) {
        const u = (t - 0.2 - 1.45 * i) / 2.1;
        if (u <= 0 || u >= 1) continue;
        const x = -0.6 + 1.2 * u;
        const jump = clamp01((u - 0.28) / 0.44);
        const y = 0.05 + 0.88 * jump * (1 - jump);
        const tip = 30 * (0.5 - jump) * (jump > 0 && jump < 1 ? 1 : 0);
        const step = jump > 0 && jump < 1 ? 0 : 0.01 * wave(t, 3);
        for (const n of [-1, 1]) put(p, "box", x + 0.026 * n, y - 0.042 + step * n, 0.0075, 0.022, "#8a96ae", { on: "space", k: 1, in: "over" });
        put(p, "cloud", x, y, 0.066, 0.05, "#ffffff", { on: "space", in: "over", b: "#ccd6e6", turn: tip });
        put(p, "oval", x + 0.058, y + 0.012, 0.025, 0.028, "#6a7690", { on: "space", in: "over", b: "#3a4152" });
        put(p, "oval", x + 0.065, y + 0.017, 0.006, 0.007, "#ffffff", { on: "space", in: "over", as: "flat" });
      }
      if (t > 4.4) zeds(p, t - 4.4, 0.16, -0.12);
      put(p, "moon", -0.44, 0.27, 0.05, 0.05, "#ffe88a", { on: "space", k: 0.5, in: "back" });
      for (let i = 0; i < 4; i++) put(p, "sparkle", -0.3 + 0.24 * i, 0.32 - 0.04 * (i % 2), 0.014 * Math.abs(wave(t, 0.4, i / 4)), 0.014 * Math.abs(wave(t, 0.4, i / 4)), "#ffffff", { on: "space", as: "flat", in: "back" });
      both(p, 0.06, chest(b) - 0.03, 0.9, { ...front, curl: 0.3 });
    },
  },
  snore: {
    lasts: 6,
    play: (p, t, b, near, _far, way) => {
      const breath = 0.5 + 0.5 * wave(t, 0.42, 0.25);
      const wakes = t > 5;
      put(p, "box", 0.13, -0.1, 0.19, 0.115, "#f4f7ff", { way, k: 0.75, turn: -20, in: "behind", b: "#a8bcd8" });
      put(p, "box", 0.13, -0.1, 0.17, 0.095, "#ffffff", { way, k: 0.75, turn: -20, in: "behind", b: "#d4e0f2" });
      hand(p, near, 0.2, -0.2, 0.75, { ...front, curl: 0.3 });
      if (!wakes) {
        p.roll = 0.32 * way;
        p.nod = 0.16 + 0.05 * breath;
        p.tall = 0.03 * breath;
        shut(p, 0);
        const size = 0.016 + 0.055 * breath;
        put(p, "oval", 0.02 * way - way * size * 0.9, -0.05 - 0.2 * size, size, size, "#d8f0ff", { as: "glass", b: "#ffffff", in: "over" });
        zeds(p, t, 0.17, 0.1, -way);
      } else {
        p.eyes = 1.3;
        p.y = 0.05 * beat(t, 5, 0.35);
        p.lookX = 0.8 * wave(t, 1.6);
        stars(p, t, 5, -0.04 * way, -0.07, 7, 0.1, "#d8f0ff");
      }
    },
  },

  // Toys and things.
  balloon: {
    lasts: 5.2,
    play: (p, t, b, near, _far, way) => {
      const lifts = ease(t, 1.2, 2.2) - ease(t, 4.2, 4.8);
      const sway = 0.02 * wave(t, 0.5);
      p.size = 0.82;
      p.y = 0.06 * lifts + 0.012 * wave(t, 0.8) * lifts;
      p.tall = 0.07 * lifts;
      p.lean = 0.05 * way * lifts;
      hand(p, near, 0.27, 0.0 + 0.07 * lifts, 0, grip);
      put(p, "tube", 0.0, 0.08, 0.003, 0.085, "#ffffff", { on: near, upright: true, as: "flat", k: 0.3 * wave(t, 0.5) });
      const [x, y] = [sway + 0.01, 0.235];
      put(p, "oval", x, y, 0.084, 0.098, "#ff3b4a", { on: near, upright: true, in: "over", b: "#a01020" });
      put(p, "oval", x - 0.03, y + 0.04, 0.014, 0.024, "#ffffff", { on: near, upright: true, in: "over", as: "flat", solid: 0.75, turn: 25 });
      put(p, "cone", x, y - 0.102, 0.014, 0.012, "#ff3b4a", { on: near, upright: true, in: "over" });
      p.lookX = 0.8 * way;
      p.lookY = lifts > 0.3 ? -0.8 : 0.9;
      p.eyes = 1 + 0.2 * lifts;
      p.turn = 0.18 * way;
    },
  },
  blowBubbles: {
    lasts: 5.2,
    play: (p, t, b, near, _far, way) => {
      const blow = during(t, 0.7, 4.2) && t % 1.6 < 1.1;
      hand(p, near, 0.23, -0.21, 0.25, grip);
      put(p, "box", 0, 0.05, 0.0055, 0.06, "#ff7ab8", { on: near, k: 1 });
      put(p, "ring", -0.005, 0.135, 0.03, 0.036, "#ff7ab8", { on: near, k: 0.18, in: "over" });
      if (blow) put(p, "oval", 0.24, -0.075, 0.03 + 0.03 * ((t % 1.6) / 1.1), 0.03 + 0.03 * ((t % 1.6) / 1.1), "#c8ecff", { way, as: "glass", b: "#ffc8f0", in: "over" });
      for (let i = 0; i < 9; i++) {
        const u = (t - 0.9 - 0.42 * i) / 2.4;
        if (u <= 0 || u >= 1) continue;
        const size = 0.024 + 0.038 * chance(i);
        const [x, y] = [0.26 - (0.2 + 0.5 * chance(i + 4)) * u * (i % 3 ? 1 : -0.35) + 0.03 * Math.sin(6 * u + i), -0.06 + 0.42 * u + 0.05 * chance(i + 7)];
        if (u < 0.93) put(p, "oval", x, y, size * Math.min(1, 6 * u), size * Math.min(1, 6 * u), ["#c8ecff", "#ffd8f4", "#e0ffd8"][i % 3]!, { way, as: "glass", b: ["#ffc8f0", "#c8e8ff", "#fff0b8"][i % 3]!, in: "over" });
        else for (let k = 0; k < 6; k++) put(p, "oval", x * way + 1.2 * size * Math.cos(k * 1.05), y + 1.2 * size * Math.sin(k * 1.05), 0.005, 0.005, "#ffffff", { as: "flat", in: "over" });
      }
      p.turn = 0.2 * way;
      p.nod = blow ? 0.06 : -0.04;
      p.tall = blow ? 0 : 0.03;
      p.lookX = blow ? 0.7 * way : 0;
      p.lookY = blow ? -0.3 : 0.9;
    },
  },
  paperPlane: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const u = clamp01((t - 1) / 2.9);
      const flies = t > 1 && u < 1;
      const a = 2 * Math.PI * 1.5 * u;
      const swing = beat(t, 0.55, 0.6);
      hand(p, near, beside(b) - 0.02 + 0.07 * swing, 0.02 + 0.03 * swing - 0.03 * beat(t, 0.2, 0.5), 0.25 - 0.6 * swing, { curl: flies ? 0.1 : 0.85 });
      const [x, y] = flies ? [0.32 * Math.cos(a) * (u > 0.94 ? 1 : 1.12), 0.1 + 0.13 * Math.sin(a) + 0.05 * Math.sin(2 * a)] : [0.3, 0.07];
      const behind = flies && Math.sin(a) > 0;
      const s = Math.sin(a) > 0 ? -1 : 1;
      const heading = flies ? s * way : -way;
      const size = behind ? 0.75 : 1.1;
      const layer = behind ? "back" : "over";
      if (t < 4.7) {
        put(p, "cone", x * way, y, 0.032 * size, 0.062 * size, "#ffffff", { in: layer, turn: -90 * heading + 10 * Math.cos(a), b: "#b8c8de" });
        put(p, "cone", x * way - 0.006 * heading, y - 0.018 * size, 0.018 * size, 0.05 * size, "#d4e0f0", { in: layer, turn: -90 * heading - 12 * heading, b: "#8aa0c0" });
      }
      if (flies) for (let i = 1; i < 9; i++) {
        const c = 2 * Math.PI * 1.5 * (u - 0.021 * i);
        if (u - 0.021 * i > 0) put(p, "oval", 0.36 * Math.cos(c) * way, 0.1 + 0.13 * Math.sin(c) + 0.05 * Math.sin(2 * c), 0.0055, 0.0055, "#ffffff", { as: "flat", solid: 0.8 - 0.08 * i, in: Math.sin(c) > 0 ? "back" : "over" });
      }
      p.lookX = 2.6 * x * way;
      p.lookY = 0.3 + 3 * (y - 0.1);
      p.turn = 0.9 * x * way;
      p.eyes = 1.08;
    },
  },
  sparkler: {
    lasts: 5.4,
    play: (p, t, b, near, _far, way) => {
      // It writes a heart into the air, and the light stays for a while.
      const path = (s: number) => {
        const a = 2 * Math.PI * clamp01((s - 0.6) / 2.8);
        return [0.28 + 0.115 * Math.sin(a) ** 3, 0.075 + 0.0072 * (13 * Math.cos(a) - 5 * Math.cos(2 * a) - 2 * Math.cos(3 * a) - Math.cos(4 * a)) - 0.018] as const;
      };
      const [x, y] = path(t);
      hand(p, near, x + 0.05, y - 0.19, 0.25, grip);
      for (let i = 0; i < 34; i++) {
        const s = 0.6 + 0.085 * i;
        if (s > t || s > 3.45) break;
        const [px, py] = path(s);
        const size = 0.011 + 0.004 * Math.sin(9 * t + i);
        put(p, "oval", px, py, size, size, "#ffb52e", { way, as: "glow", b: "#fff6c8", in: "over" });
      }
      line(p, x + 0.045, y - 0.15, x, y, 0.004, "#8a94a4", { way });
      if (t < 3.5) {
        put(p, "oval", x, y, 0.09, 0.09, "#ffb52e", { way, as: "aura", b: "#ffffff", in: "over" });
        for (let i = 0; i < 9; i++) {
          const a = i * 0.7 + 21 * chance(Math.floor(t * 24) + i);
          const r = 0.02 + 0.045 * chance(Math.floor(t * 24) * 3 + i);
          line(p, x + 0.4 * r * Math.cos(a), y + 0.4 * r * Math.sin(a), x + r * Math.cos(a), y + r * Math.sin(a), 0.0025, "#fff6c8", { way, as: "flat", in: "over" });
        }
      } else put(p, "heart", 0.28, 0.06, 0.1, 0.1, "#ff5a8a", { way, as: "aura", b: "#ffd0e0", in: "over", solid: 0.8 });
      p.turn = 0.2 * way;
      p.lookX = 3 * x * way * 0.9;
      p.lookY = 5 * y;
      p.eyes = 1.1;
    },
  },
  cubeTwist: {
    lasts: 5,
    play: (p, t, b) => {
      const y = chest(b) - 0.035;
      const n = Math.floor(t / 0.42);
      const u = (t % 0.42) / 0.42;
      const done = t > 3.5;
      const cell = 0.047;
      const slides = done ? 0 : ease(u, 0.1, 0.8) * cell;
      put(p, "box", 0, y, 1.62 * cell, 1.62 * cell, "#14171d", { k: 0.15, turn: done ? 12 * wave(t, 0.8) : 4 * wave(t, 1.2) });
      for (let r = -1; r < 2; r++)
        for (let c = -1; c < 2; c++) {
          const row = n % 2 === 0 && r === (n % 3) - 1;
          const column = n % 2 === 1 && c === (n % 3) - 1;
          const [x, high] = [c * cell + (row ? slides : 0), r * cell + (column ? slides : 0)];
          const fits = Math.max(0, 1 - Math.max(0, Math.max(Math.abs(x), Math.abs(high)) - cell) / cell);
          const tone = done ? "#3ddc84" : RAINBOW[Math.floor(chance(9 * n + 3 * (r + 1) + c + 1) * 6)]!;
          const a = (done ? 12 * wave(t, 0.8) : 4 * wave(t, 1.2)) * (Math.PI / 180);
          put(p, "box", x * Math.cos(a) - high * Math.sin(a), y + x * Math.sin(a) + high * Math.cos(a), 0.021 * (row ? fits : 1), 0.021 * (column ? fits : 1), tone, { k: 0.25, turn: (a * 180) / Math.PI });
        }
      const w = done ? 0 : wave(t, 2.4);
      hand(p, "left", 0.15, y - 0.025 + 0.03 * w, 0.7, { ...front, curl: 0.35 });
      hand(p, "right", 0.15, y - 0.025 - 0.03 * w, 0.7, { ...front, curl: 0.35 });
      if (done) stars(p, t, 3.5, 0, y, 12, 0.3);
      p.nod = done ? -0.05 : 0.2;
      p.lookY = done ? 0.2 : -0.9;
      p.lookX = done ? 0 : 0.3 * wave(t, 1.2);
      p.eyes = done ? 1.2 : 1;
      p.y = 0.04 * beat(t, 3.5, 0.4);
      if (!done) shut(p, 0.75);
    },
  },
  rollDice: {
    lasts: 4.6,
    play: (p, t, b, near, _far, way) => {
      const shakes = t < 1.3;
      hand(p, near, shakes ? 0.17 : 0.24, (shakes ? -0.14 : -0.2) + (shakes ? 0.035 * wave(t, 3.6) : 0), shakes ? 0.3 : -0.3, shakes ? grip : front);
      if (shakes) for (const s of [-1, 1]) put(p, "arc", 0.075 * s, 0, 0.05, 0.005, "#ffffff", { on: near, k: 0.7, turn: -90 * s, as: "flat", solid: 0.7, in: "over" });
      else for (const [i, goal] of [[0, -0.11], [1, 0.07]] as const) {
        const u = clamp01((t - 1.3 - 0.08 * i) / 1.5);
        const x = way * 0.2 + (goal - way * 0.2) * (1 - (1 - u) ** 2);
        const bounce = 0.17 * Math.abs(Math.sin(u * 3 * Math.PI)) * (1 - u);
        const y = -0.36 + bounce + 0.14 * (1 - u) ** 3;
        const a = 540 * (1 - u) ** 1.6 * -way + (i ? 9 : -7);
        const r = (a * Math.PI) / 180;
        put(p, "box", x, y, 0.062, 0.062, "#ffffff", { k: 0.3, turn: a, b: "#c0cce0", in: "over" });
        const pips = u < 1 ? 1 + Math.floor(6 * chance(Math.floor(t * 11) + 5 * i)) : 6;
        const places: [number, number][] = [];
        if (pips % 2) places.push([0, 0]);
        if (pips > 1) places.push([-1, 1], [1, -1]);
        if (pips > 3) places.push([1, 1], [-1, -1]);
        if (pips > 5) places.push([-1, 0], [1, 0]);
        for (const [dx, dy] of places) {
          const [px, py] = [0.031 * dx, 0.031 * dy];
          put(p, "oval", x + px * Math.cos(r) - py * Math.sin(r), y + px * Math.sin(r) + py * Math.cos(r), 0.0105, 0.0105, "#e8303a", { as: "flat", in: "over" });
        }
      }
      if (t > 2.9) {
        stars(p, t, 2.95, -0.02, -0.3, 12, 0.3);
        both(p, b.wide + 0.11, 0.09 + 0.03 * wave(t, 2.4), 0, { curl: 1 });
        p.y = 0.035 * Math.abs(wave(t, 1.2));
        p.eyes = 1.15;
      } else {
        p.lookY = shakes ? -0.2 : -1;
        p.nod = shakes ? 0 : 0.2;
      }
    },
  },
  stackBlocks: {
    lasts: 5.8,
    play: (p, t, b, near, _far, way) => {
      const falls = t > 4;
      const u = Math.max(0, t - 4);
      const low = -0.52;
      const tones = ["#ff5a5f", "#ffa62b", "#3ddc84", "#38b6ff", "#a06bff"];
      const drop = 0.72;
      const wobble = t > 2.4 && !falls ? 0.014 * (t - 2.4) * wave(t, 1.1) : 0;
      tones.forEach((tone, i) => {
        const v = clamp01((t - 0.35 - drop * i) / 0.42);
        if (v <= 0) return;
        const y = low + 0.093 * i + 0.16 * (1 - v) ** 2;
        const x = -0.02 + (i % 2 ? 0.012 : -0.008) + wobble * i * 1.4 + (falls ? (i - 1.5) * 0.17 * u * (i % 2 ? 1 : -0.7) : 0);
        const high = falls ? Math.max(low - 0.02 * (i % 2), y - 1.5 * u * u + 0.12 * i * u * 0.3) : y;
        put(p, "box", x, high, 0.052, 0.045, tone, { way, k: 0.25, in: "over", turn: falls ? 200 * u * (i % 2 ? -1 : 1) * clamp01(i) : 3 * (i % 2 ? 1 : -1) + 90 * wobble * i });
        put(p, i % 2 ? "star" : "heart", x, high, 0.019, 0.019, "#ffffff", { way, as: "flat", k: 0.45, in: "over", solid: 0.9, turn: falls ? 200 * u * (i % 2 ? -1 : 1) * clamp01(i) : 0 });
      });
      const n = Math.min(4, Math.floor(Math.max(0, t - 0.35) / drop));
      const v = clamp01((t - 0.35 - drop * n) / 0.42);
      if (!falls && t < 3.7) hand(p, near, 0.1 + 0.08 * v, Math.min(0.12, low + 0.093 * n + 0.06 + 0.12 * (1 - v)), 0.7, { ...front, curl: 0.5 });
      else if (falls) both(p, b.wide + 0.08, 0.0, 0.1);
      p.lookY = falls ? -0.6 : -0.9 + 0.35 * n;
      p.nod = falls ? 0 : 0.16 - 0.06 * n;
      p.eyes = falls ? 1.3 : t > 3 ? 1.12 : 1;
      if (falls && t < 4.4) p.y = 0.03 * beat(t, 4, 0.3);
      p.roll = falls ? 0 : 60 * wobble * 0.05;
    },
  },
  puppets: {
    lasts: 5.2,
    play: (p, t, b, near, _far, way) => {
      const turn = Math.floor(t / 0.95) % 2 === 0;
      for (const side of ["left", "right"] as const) {
        const talks = (side === near) === turn;
        const open = talks ? Math.max(0, wave(t, 3)) : 0;
        const nod = talks ? 0.025 * wave(t, 1.5) : 0;
        hand(p, side, beside(b) - 0.03, -0.04 + nod, 0.18 * (talks ? 1 : -0.4), { ...front, curl: 0.9 });
        const own = side === near;
        const [tone, deep] = own ? ["#ff7a4a", "#b83a10"] : ["#5ac86a", "#1f7a34"];
        const up = 0.05;
        put(p, "box", 0, -0.045, 0.043, 0.055, tone!, { on: side, in: "over", b: deep!, k: 0.4 });
        for (const n of [0, 1]) put(p, "box", 0, -0.03 - 0.03 * n, 0.042, 0.007, "#ffffff", { on: side, in: "over", as: "flat", k: 0.5, solid: 0.85 });
        put(p, "oval", -0.028, up - 0.012 - 0.02 * open, 0.052, 0.026, tone!, { on: side, in: "over", b: deep!, turn: 8 * open });
        put(p, "oval", -0.036, up + 0.002, 0.044, 0.008 + 0.018 * open, "#8a1020", { on: side, in: "over", as: "flat" });
        put(p, "oval", -0.012, up + 0.03 + 0.01 * open, 0.062, 0.036, tone!, { on: side, in: "over", b: deep! });
        for (const n of [0, 1]) {
          put(p, "oval", -0.03 + 0.034 * n, up + 0.068, 0.017, 0.019, "#ffffff", { on: side, in: "over", b: "#dfe6ee" });
          put(p, "oval", -0.036 + 0.034 * n, up + 0.066, 0.008, 0.009, "#14171d", { on: side, in: "over", as: "flat" });
        }
        if (own) for (const n of [-1, 0, 1]) put(p, "horn", 0.02 * n, up + 0.105, 0.008, 0.022, "#ffe14d", { on: side, in: "over", turn: -20 * n });
        else put(p, "cone", 0, up + 0.11, 0.026, 0.026, "#a06bff", { on: side, in: "over" });
      }
      p.turn = (turn ? 0.28 : -0.28) * way;
      p.lookX = (turn ? 0.9 : -0.9) * way;
      p.roll = (turn ? -0.06 : 0.06) * way;
      p.eyes = 1.08;
    },
  },
  sunglasses: {
    lasts: 4.6,
    play: (p, t, b, near, _far, way) => {
      const on = ease(t, 0.3, 0.95);
      const y = (b.eyeY / b.half) + 1.7 * (1 - on);
      const x = b.eyeX / b.wide;
      const wide = Math.min(0.058, b.eyeX * 0.84);
      put(p, "box", 0, y + 0.13, b.eyeX * 0.6, 0.008, "#14171d", { on: "head", in: "over", k: 1 });
      for (const s of [-1, 1]) {
        put(p, "box", x * s, y, wide, 0.042, "#2a3040", { on: "head", in: "over", k: 0.75, b: "#06070a", turn: 3 * s });
        put(p, "box", x * s - 0.12, y + 0.08, 0.006, 0.034, "#ffffff", { on: "head", in: "over", k: 1, turn: -32, as: "flat", solid: 0.65 });
        put(p, "box", x * s - 0.02, y + 0.04, 0.0035, 0.026, "#ffffff", { on: "head", in: "over", k: 1, turn: -32, as: "flat", solid: 0.45 });
      }
      if (during(t, 0.2, 1.3)) hand(p, near, b.wide + 0.03, 0.02 + 0.22 * (1 - on), 0.75, { ...front, curl: 0.8, point: 0.7 });
      else if (t > 1.6) hand(p, near, beside(b) - 0.02, -0.09, 0.05, { curl: 1, point: 1, thumb: 1 });
      const gleam = Math.sin(Math.PI * clamp01((t - 1.3) / 0.7));
      if (gleam > 0.02) put(p, "sparkle", x * way, y + 0.25, 0.075 * gleam, 0.075 * gleam, "#ffffff", { on: "head", in: "over", as: "glow", b: "#ffffff", turn: 60 * gleam });
      p.nod = 0.13 * beat(t, 1.2, 0.5) + (t > 2 ? 0.08 * Math.abs(wave(t, 0.8)) : 0);
      p.turn = 0.18 * way * ease(t, 1.4, 1.9);
      p.roll = -0.1 * way * ease(t, 1.4, 1.9);
      p.tall = 0.02;
    },
  },
  gentleman: {
    lasts: 4.8,
    play: (p, t, b, near, _far, way) => {
      // Top hat, moustache and a glass for one eye: it raises its hat to you.
      const up = ease(t, 1.1, 1.6) - ease(t, 2.6, 3.1);
      const wiggle = during(t, 3.2, 4.4) ? 12 * wave(t, 2.6) : 0;
      p.size = 0.84;
      const [x, y, a] = [0.07 * up, b.half * 0.8 + 0.06 * up, -24 * up];
      const r = (a * Math.PI) / 180;
      const at = (high: number) => [x - high * Math.sin(r), y + high * Math.cos(r)] as const;
      put(p, "box", ...at(0.1), 0.088, 0.09, "#4a5266", { way, turn: a, k: 0.14, b: "#14171d", in: "over" });
      put(p, "box", ...at(0.035), 0.09, 0.019, "#e8404a", { way, turn: a, k: 0.2, b: "#9a1420", in: "over" });
      put(p, "oval", ...at(0.008), 0.155, 0.025, "#5a647c", { way, turn: a, b: "#14171d", in: "over" });
      hand(p, near, up > 0.02 || during(t, 0.7, 3.3) ? 0.17 + x : beside(b), up > 0.02 || during(t, 0.7, 3.3) ? Math.min(0.25, y + 0.02 - 0.06 * up) : -0.2, 0.45, { ...front, curl: 0.6 });
      for (const s of [-1, 1]) {
        const tip = 60 + s * wiggle;
        put(p, "horn", 0.4 * s, -0.36, 0.027, 0.062, "#e08a3a", { on: "head", in: "over", turn: -s * tip, k: 0.9 * s, b: "#6a300a" });
        put(p, "oval", 0.17 * s, -0.43, 0.036, 0.024, "#e08a3a", { on: "head", in: "over", b: "#6a300a", turn: 14 * s });
      }
      const [gx, gy] = [(b.eyeX / b.wide) * -way, b.eyeY / b.half];
      put(p, "ring", gx, gy, 0.05, 0.052, "#ffcf4a", { on: "head", in: "over", k: 0.15, as: "metal", b: "#8a5a10" });
      put(p, "tube", gx - 0.3 * way, gy - 0.75, 0.0036, 0.07, "#ffcf4a", { on: "head", in: "over", as: "flat", k: -0.3 * way });
      p.nod = 0.16 * up - 0.03;
      p.lean = 0.05 * up * way;
      p.roll = 0.06 * way * up + 0.05 * wave(t, 0.7);
      p.eyes = during(t, 3.4, 3.8) ? 1.2 : 1;
      p.tall = 0.02;
      p.lookX = 0.3 * wave(t, 0.35);
    },
  },
  mirror: {
    lasts: 4.8,
    play: (p, t, b, near, far, way) => {
      hand(p, near, 0.32, -0.12, -0.05, grip);
      put(p, "box", 0, -0.03, 0.013, 0.055, "#ffcf4a", { on: near, k: 0.7, as: "metal", b: "#9a6410" });
      put(p, "oval", 0, 0.115, 0.078, 0.092, "#ffcf4a", { on: near, in: "over", as: "metal", b: "#9a6410" });
      put(p, "oval", 0, 0.115, 0.064, 0.078, "#bfe4ff", { on: near, in: "over", b: "#6ab0e8" });
      // What it sees there.
      put(p, "oval", -0.005, 0.095, 0.036, 0.036, "#eaf6ff", { on: near, in: "over", as: "flat" });
      const closed = during(t, 2.7, 3.2);
      for (const s of [-1, 1]) put(p, closed && s < 0 ? "box" : "oval", -0.005 + 0.015 * s, 0.102, 0.0055, closed && s < 0 ? 0.0018 : 0.0085, "#2a4a78", { on: near, in: "over", as: "flat" });
      put(p, "curve", -0.005, 0.082, 0.012, 0.0026, "#2a4a78", { on: near, in: "over", as: "flat", k: 0.8 });
      const sweep = 0.02 + 0.05 * ((t * 0.7) % 1);
      put(p, "box", sweep - 0.035, 0.135, 0.005, 0.034, "#ffffff", { on: near, in: "over", as: "flat", k: 1, turn: -30, solid: 0.7 });
      hand(p, far, b.wide * (0.8 - 0.35 * Math.abs(wave(t, 0.5))), b.half * 0.95, 1, { ...front, curl: 0.2 });
      if (closed) p[near === "left" ? "openLeft" : "openRight"] = 0;
      if (closed) put(p, "sparkle", 0.17 * way, 0.09, 0.034, 0.034, "#ffe14d", { as: "flat", in: "over" });
      p.turn = 0.28 * way;
      p.lookX = 0.8 * way;
      p.roll = -0.12 * way + 0.06 * wave(t, 0.5);
    },
  },
  selfie: {
    lasts: 5,
    play: (p, t, b, near, far, way) => {
      const flash = beat(t, 2, 0.35);
      const shown = ease(t, 2.6, 3.1);
      hand(p, near, 0.38, 0.03, 0.15, grip);
      put(p, "box", 0, 0.05, 0.042, 0.075, "#2b2f3a", { on: near, k: 0.25, b: "#0c0e13" });
      put(p, "box", 0, 0.05, 0.036, 0.066, "#5ac8ff", { on: near, k: 0.15, b: "#2f6be8" });
      put(p, "oval", 0.026, 0.108, 0.008, 0.008, "#ffffff", { on: near, as: "flat" });
      if (t < 2) for (let i = 0; i < 3; i++) if (t > 0.5 + 0.5 * i) put(p, "oval", way * (0.3 + 0.03 * i), 0.24, 0.01, 0.01, "#ff3b4a", { as: "glow", b: "#ffd0d0", in: "over" });
      if (flash > 0) {
        put(p, "oval", 0.38 * way, 0.12, 0.7 * flash, 0.7 * flash, "#ffffff", { as: "aura", b: "#ffffff", in: "over" });
        put(p, "sparkle", 0.38 * way, 0.12, 0.16 * flash, 0.16 * flash, "#ffffff", { as: "flat", in: "over" });
      }
      if (t < 2.4) hand(p, far, beside(b) - 0.03, 0.0, 0.1, { curl: 1, point: 1, thumb: 1 });
      if (shown > 0) {
        // The picture comes out.
        const [x, y] = [-0.33 * way, -0.1 + 0.2 * shown];
        put(p, "box", x, y, 0.088 * shown, 0.1 * shown, "#ffffff", { k: 0.08, b: "#dfe6ee", turn: 7 * way, in: "over" });
        put(p, "box", x - 0.002 * way, y + 0.017, 0.07 * shown, 0.066 * shown, "#7a5aff", { k: 0.08, b: "#ff7ab8", turn: 7 * way, in: "over" });
        put(p, "oval", x, y + 0.02, 0.033 * shown, 0.034 * shown, "#ffe0b0", { in: "over", b: "#e0a860" });
        for (const s of [-1, 1]) put(p, "oval", x + 0.012 * s, y + 0.026, 0.0045 * shown, 0.007 * shown, "#14171d", { as: "flat", in: "over" });
        put(p, "curve", x, y + 0.009, 0.013 * shown, 0.003, "#14171d", { as: "flat", k: 0.9, in: "over" });
      }
      p.turn = shown > 0.4 ? -0.25 * way : 0.2 * way;
      p.lookX = shown > 0.4 ? -0.8 * way : 0.8 * way;
      p.lookY = 0.4;
      p.roll = t < 2.4 ? -0.14 * way : 0;
      shut(p, flash > 0.3 ? 0.05 : 1);
      p.eyes = 1.06;
    },
  },
  openGift: {
    lasts: 5.4,
    play: (p, t, b) => {
      const y = chest(b) - 0.1;
      const open = ease(t, 1.5, 1.8);
      const shake = t < 1.5 ? 0.012 * wave(t, 4) * (t > 0.7 ? 1 : 0.3) : 0;
      if (open) {
        put(p, "oval", 0, y + 0.1, 0.3, 0.3, "#ffd84d", { as: "aura", b: "#ffffff", solid: 0.8 * open });
        for (let i = 0; i < 12; i++) {
          const u = (t - 1.6 - 0.09 * (i % 6)) / 2.6;
          if (u <= 0 || u >= 1) continue;
          const a = -1.1 + (2.2 * i) / 11;
          const out = 1 - (1 - u) ** 2;
          const size = 0.034 * Math.min(1, 6 * u) * Math.min(1, 4 * (1 - u));
          put(p, (["star", "heart", "sparkle", "gem"] as const)[i % 4]!, 0.42 * Math.sin(a) * out + 0.02 * Math.sin(8 * u + i), y + 0.06 + 0.56 * Math.cos(a) * out - 0.22 * u * u, size, size, RAINBOW[i % 6]!, { k: i % 4 === 3 ? 6 : 0.45, in: "over", turn: 120 * u * (i % 2 ? 1 : -1) });
        }
      }
      put(p, "box", shake, y - 0.02, 0.105, 0.078, "#a06bff", { k: 0.12, b: "#5a2cb8", in: "over" });
      put(p, "box", shake, y - 0.02, 0.018, 0.078, "#ffe14d", { in: "over", b: "#d89a10" });
      const [lx, ly, la] = [0.2 * open + shake, y + 0.08 + 0.1 * open - 0.24 * ease(t, 1.9, 2.6), -55 * open - 60 * ease(t, 1.9, 2.6)];
      put(p, "box", lx, ly, 0.12, 0.024, "#b48aff", { k: 0.3, turn: la, b: "#6a3ac8", in: "over" });
      const [c, s] = [Math.cos((la * Math.PI) / 180), Math.sin((la * Math.PI) / 180)];
      for (const n of [-1, 1]) put(p, "ring", lx + 0.026 * n * c - 0.042 * s, ly + 0.026 * n * s + 0.042 * c, 0.026, 0.018, "#ffe14d", { k: 0.45, turn: la - 25 * n, in: "over", b: "#d89a10" });
      both(p, open ? b.wide + 0.09 : 0.15, open ? 0.04 : y - 0.03, open ? -0.2 : 0.6, open ? {} : { ...front, curl: 0.3 });
      p.nod = open ? -0.05 : 0.18;
      p.lookY = open ? 0.5 : -0.9;
      p.eyes = open ? 1.24 : 1.04;
      p.y = 0.035 * beat(t, 1.6, 0.4);
      confetti(p, t - 1.7, 0, y + 0.05, 1, 10);
    },
  },
  readBook: {
    lasts: 6,
    play: (p, t, b) => {
      const y = chest(b) - 0.02;
      const turns = clamp01((t % 2.6 - 1.9) / 0.6);
      for (const s of [-1, 1]) {
        put(p, "box", 0.083 * s, y - 0.007, 0.092, 0.092, "#2f6be8", { k: 0.1, turn: 7 * s, b: "#173a8a" });
        put(p, "box", 0.077 * s, y + 0.002, 0.078, 0.082, "#fffaf0", { k: 0.06, turn: 7 * s, b: "#e0d4bc" });
        for (let i = 0; i < 5; i++) put(p, "box", 0.077 * s, y + 0.05 - 0.024 * i, i === 4 ? 0.034 : 0.056, 0.0036, i === 0 ? "#e8404a" : "#8a94a8", { k: 1, turn: 7 * s, as: "flat" });
      }
      if (turns > 0 && turns < 1) {
        const c = Math.cos(Math.PI * turns);
        put(p, "box", 0.077 * c, y + 0.012 + 0.028 * Math.sin(Math.PI * turns), Math.max(0.004, 0.078 * Math.abs(c)), 0.082, "#ffffff", { k: 0.06, turn: 14 * c, b: "#d8ccb4", in: "over" });
      }
      hand(p, "left", 0.215, y - 0.06, 0.5, { ...front, curl: 0.5 });
      hand(p, "right", turns > 0 ? 0.215 - 0.3 * turns : 0.215, turns > 0 ? y + 0.05 * Math.sin(Math.PI * turns) - 0.03 : y - 0.06, 0.5, { ...front, curl: 0.5 });
      const line_ = (t * 1.4) % 1;
      p.lookX = -0.8 + 1.6 * line_;
      p.lookY = -0.85;
      p.nod = 0.22;
      p.turn = 0.1 * (line_ - 0.5);
      // The story comes out of it.
      stream(t, 5, 2.4, (i, up, size) => put(p, (["star", "heart", "note", "moon", "sparkle"] as const)[i % 5]!, 0.2 * (2 * chance(i) - 1) * (0.4 + up), y + 0.1 + 0.42 * up, 0.024 * size, 0.026 * size, RAINBOW[i % 6]!, { k: 0.45, as: "flat", in: Math.abs(chance(i) - 0.5) > 0.3 ? "over" : "back" }));
    },
  },
} satisfies Record<string, Move>;
