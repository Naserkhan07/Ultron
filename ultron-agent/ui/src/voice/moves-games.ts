import {
  beat, beside, both, burst, chance, chest, clamp01, during, ease, flame, front, grip, hand, line, notes, pointing, put, RAINBOW, shut, stars,
  steam, stream, sweat, wave, type Move,
} from "./face-pose";

// What Ultron does for fun when there is nothing else to do: it makes music, eats and plays.

export const GAMES = {
  // Music.
  guitar: {
    lasts: 5,
    play: (p, t, b, near, far, way) => {
      const y = chest(b) - 0.05;
      put(p, "oval", 0.08, y, 0.1, 0.085, "#d9772b", { way, b: "#8a3d12" });
      put(p, "oval", -0.03, y + 0.045, 0.072, 0.066, "#d9772b", { way, b: "#8a3d12" });
      put(p, "oval", 0.02, y + 0.022, 0.03, 0.03, "#2a120a", { way, as: "flat" });
      line(p, 0, y + 0.03, -0.32, y + 0.165, 0.013, "#5a2c14", { way });
      put(p, "box", -0.345, y + 0.175, 0.032, 0.02, "#3a1a0c", { way, k: 0.4, turn: -22 });
      for (const n of [-1, 0, 1]) line(p, 0.1, y - 0.012 + 0.006 * n, -0.33, y + 0.168 + 0.006 * n, 0.0014, "#fff0c8", { way, as: "flat" });
      hand(p, near, 0.06, y + 0.03 * wave(t, 2.6), 1.15, { ...front, curl: 0.45 });
      hand(p, far, 0.25, y + 0.12, 0.5 + 0.1 * wave(t, 0.65), { ...front, curl: 0.75 });
      notes(p, t, 0.3, 0.02, way);
      p.roll = 0.1 * wave(t, 0.65);
      p.lean = 0.05 * wave(t, 0.65);
      p.nod = 0.08 * Math.abs(wave(t, 1.3));
      shut(p, during(t, 1.4, 3.6) ? 0.1 : 1);
    },
  },
  violin: {
    lasts: 4.6,
    play: (p, t, b, near, far, way) => {
      const y = -b.half - 0.05;
      const bow = 0.09 * wave(t, 0.7);
      put(p, "oval", -0.1, y - 0.005, 0.06, 0.045, "#b5522a", { way, b: "#6e2510", turn: -14 });
      put(p, "oval", -0.17, y + 0.012, 0.045, 0.036, "#b5522a", { way, b: "#6e2510", turn: -14 });
      line(p, -0.16, y + 0.01, -0.36, y + 0.06, 0.009, "#2e130a", { way });
      line(p, -0.13 + bow, y - 0.13, -0.1 + bow, y + 0.13, 0.0045, "#f4e3c0", { way, as: "flat", in: "over" });
      hand(p, near, -0.1 + bow, y - 0.15, 0.4, { ...front, curl: 0.8 });
      hand(p, far, 0.34, y + 0.02, 0.4, { ...front, curl: 0.7 });
      notes(p, t, -0.34, 0.08, way);
      p.roll = -0.16 * way + 0.04 * wave(t, 0.7);
      p.lean = -0.05 * way * wave(t, 0.35);
      shut(p, 0.1);
    },
  },
  trumpet: {
    lasts: 4.2,
    play: (p, t, b, near, _far, way) => {
      const y = -b.half * 0.55;
      const puff = Math.max(0, wave(t, 0.9));
      line(p, 0.03, y, 0.32, y + 0.05, 0.011, "#ffcf4a", { way, as: "metal", b: "#a86a10" });
      put(p, "ring", 0.19, y + 0.0, 0.065, 0.03, "#ffcf4a", { way, k: 0.3, as: "metal", b: "#a86a10", turn: 10 });
      for (const n of [0, 1, 2]) put(p, "box", 0.15 + 0.03 * n, y + 0.055 - 0.012 * Math.max(0, wave(t, 2.2, n / 3)), 0.008, 0.02, "#fff0b8", { way, k: 0.5, as: "metal", b: "#a86a10", turn: 10 });
      put(p, "cone", 0.36, y + 0.057, 0.066 + 0.008 * puff, 0.05, "#ffd95e", { way, k: 0.2, turn: 100, as: "metal", b: "#b87514" });
      hand(p, near, 0.19, y - 0.04, 0.35, { ...front, curl: 0.8 });
      stream(t, 3, 1.1, (i, out, size) => put(p, "note", 0.42 + 0.09 * out, y + 0.05 + 0.12 * out + 0.02 * (i % 2), 0.028 * size, 0.04 * size, RAINBOW[(2 * i) % 6]!, { way, as: "flat", in: "over" }));
      p.turn = 0.3 * way;
      p.nod = -0.1 - 0.06 * puff;
      p.tall = 0.03 * puff;
      shut(p, during(t, 0.5, 3.6) ? 0.15 : 1);
    },
  },
  drums: {
    lasts: 4.4,
    play: (p, t, b) => {
      const y = chest(b) - 0.16;
      for (const [side, way] of [["left", -1], ["right", 1]] as const) {
        const hit = Math.max(0, wave(t, 2, way > 0 ? 0 : 0.5));
        put(p, "box", 0.13, y - 0.06, 0.1, 0.055, way > 0 ? "#e8404a" : "#2f8be8", { way, k: 0.25 });
        put(p, "oval", 0.13, y - 0.008 * hit, 0.104, 0.026, "#fdf6e6", { way, b: "#cfc3a4" });
        put(p, "ring", 0.13, y, 0.104, 0.026, "#dfe6ee", { way, k: 0.22, as: "metal", b: "#6a7480" });
        hand(p, side, 0.2, y + 0.18 - 0.07 * hit, 0.5, grip);
        put(p, "box", -0.05, -0.03, 0.007, 0.1, "#f0c890", { on: side, k: 1, turn: 150 - 24 * hit });
        if (hit > 0.7) put(p, "arc", 0.13, y + 0.035, 0.06 + 0.06 * hit, 0.004, "#ffe14d", { way, k: 0.7, as: "flat", solid: 0.7 });
      }
      put(p, "oval", 0.38, -0.17, 0.09, 0.016, "#ffd24a", { b: "#9a6410", as: "metal", turn: 12 * wave(t, 1), in: "behind" });
      line(p, 0.38, -0.18, 0.38, -0.55, 0.006, "#9aa4b0", { in: "back" });
      p.nod = 0.16 * Math.abs(wave(t, 1));
      p.roll = 0.08 * wave(t, 1);
      p.y = 0.012 * Math.abs(wave(t, 1));
    },
  },
  piano: {
    lasts: 4.6,
    play: (p, t, b) => {
      const y = chest(b) - 0.12;
      const [left, right] = [Math.floor(t * 3) * 3 % 5, Math.floor(t * 3 + 0.5) * 2 % 5];
      put(p, "box", 0, y - 0.02, 0.33, 0.085, "#2b2f3a", { k: 0.2 });
      for (let i = 0; i < 10; i++) {
        const down = i === left || i === right + 5;
        put(p, "box", -0.27 + 0.06 * i, y - 0.028 - (down ? 0.008 : 0), 0.027, 0.062, down ? RAINBOW[i % 6]! : "#ffffff", { b: down ? "#ffffff" : "#cdd5e0", k: 0.2 });
      }
      for (const i of [0, 1, 3, 4, 5, 7, 8]) put(p, "box", -0.24 + 0.06 * i, y + 0.005, 0.014, 0.034, "#15171d", { k: 0.2 });
      hand(p, "left", 0.24 - 0.06 * left, y + 0.08 + 0.02 * wave(t, 3), 0.25, { ...front, curl: 0.35 });
      hand(p, "right", 0.06 + 0.06 * right, y + 0.08 + 0.02 * wave(t, 3, 0.5), 0.25, { ...front, curl: 0.35 });
      notes(p, t, 0.32, -0.05);
      notes(p, t + 0.5, 0.32, 0, -1);
      p.lean = 0.07 * wave(t, 0.5);
      p.roll = 0.12 * wave(t, 0.5);
      p.nod = 0.1;
      p.lookY = -0.6;
    },
  },
  sing: {
    lasts: 5,
    play: (p, t, b, near, far, way) => {
      const high = 0.5 + 0.5 * wave(t, 0.45);
      put(p, "cone", 0.02, 0.02, 0.34, 0.42, "#fff3b0", { way, k: 0.12, as: "flat", solid: 0.16, in: "back" });
      hand(p, near, 0.08, -b.half - 0.07, 0.3, grip);
      put(p, "box", -0.002, 0.02, 0.014, 0.06, "#3a4152", { on: near, k: 0.6 });
      put(p, "oval", -0.002, 0.082, 0.032, 0.034, "#dfe6ee", { on: near, as: "metal", b: "#59616e" });
      hand(p, far, beside(b) + 0.06 * high, -0.1 + 0.2 * high, -0.3);
      notes(p, t, 0.22, -0.02, way);
      notes(p, t + 0.8, 0.24, 0.02, -way);
      p.nod = -0.18 * high;
      p.roll = 0.12 * way * wave(t, 0.45);
      p.lean = 0.07 * wave(t, 0.45) * way;
      p.tall = 0.05 * high;
      shut(p, high > 0.45 ? 0.05 : 1);
    },
  },
  maracas: {
    lasts: 3.8,
    play: (p, t, b) => {
      for (const [side, way] of [["left", -1], ["right", 1]] as const) {
        const shake = wave(t, 2.8, way > 0 ? 0 : 0.5);
        hand(p, side, beside(b) + 0.02, -0.08 + 0.05 * shake, 0.25 * shake, grip);
        put(p, "box", 0, 0.03, 0.01, 0.07, "#f0c890", { on: side, k: 1 });
        put(p, "oval", 0, 0.125, 0.048, 0.056, way > 0 ? "#ff5a5f" : "#ffa62b", { on: side });
        put(p, "box", 0, 0.125, 0.046, 0.01, "#ffffff", { on: side, k: 0.5, as: "flat" });
        put(p, "box", 0, 0.15, 0.036, 0.006, "#38b6ff", { on: side, k: 0.5, as: "flat" });
        if (Math.abs(shake) > 0.6) for (const n of [0, 1]) put(p, "arc", 0.075 + 0.022 * n, 0.13, 0.04, 0.0045, "#ffffff", { on: side, k: 0.7, turn: -90, as: "flat", solid: 0.7 });
      }
      p.x = 0.03 * wave(t, 0.7);
      p.lean = 0.1 * wave(t, 0.7);
      p.roll = -0.12 * wave(t, 0.7);
      p.y = 0.025 * Math.abs(wave(t, 1.4));
    },
  },
  spinRecord: {
    lasts: 4.8,
    play: (p, t, b, near, far, way) => {
      const y = chest(b) - 0.09;
      const scratch = during(t, 1.6, 3.2) ? 3 * wave(t, 1.8) : 5 * t;
      put(p, "arc", 0, 0.03, b.wide + 0.02, 0.012, "#2b2f3a", { k: 1.5, in: "over" });
      for (const side of [-1, 1]) put(p, "box", side * (b.wide + 0.022), -0.005, 0.026, 0.05, "#a06bff", { k: 0.8, in: "over" });
      put(p, "box", 0, y, 0.24, 0.13, "#39404f", { k: 0.2, b: "#1b1f28" });
      put(p, "oval", 0, y, 0.115, 0.115, "#111319", { as: "flat" });
      for (const r of [0.095, 0.075, 0.055]) put(p, "ring", 0, y, r, r, "#343a48", { k: 0.03, as: "flat" });
      put(p, "oval", 0, y, 0.04, 0.04, "#ff5a8a", { as: "flat" });
      for (const n of [0, 1]) put(p, "box", 0.078 * Math.cos(-scratch + n * Math.PI), y + 0.078 * Math.sin(-scratch + n * Math.PI), 0.03, 0.005, "#aab4c8", { k: 1, as: "flat", turn: (-scratch * 180) / Math.PI });
      put(p, "star", 0, y, 0.02, 0.02, "#fff2a8", { k: 0.45, as: "flat", turn: (-scratch * 180) / Math.PI });
      hand(p, near, 0.09 + 0.02 * wave(t, 1.8), y + 0.03, 0.6, { ...front, curl: 0.2 });
      if (t % 2.4 < 1.2) hand(p, far, b.wide + 0.05, -0.02, 0.35, front);
      else hand(p, far, beside(b) + 0.04, 0.06 + 0.03 * wave(t, 1.9), 0, pointing);
      for (let i = 0; i < 5; i++) put(p, "box", (0.3 + 0.045 * i) * way, y - 0.09 + 0.03 * Math.abs(wave(t, 1.6, i * 0.23)), 0.016, 0.02 + 0.045 * Math.abs(wave(t, 1.6, i * 0.23)), RAINBOW[i]!, { k: 0.3, as: "flat", in: "behind" });
      p.nod = 0.14 * Math.abs(wave(t, 0.95));
      p.turn = -0.12 * way;
    },
  },

  // Food.
  coffee: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const sip = ease(t, 1.3, 1.9) - ease(t, 3, 3.5);
      hand(p, near, 0.26 - 0.17 * sip, -0.24 + 0.1 * sip, 0.15 + 0.35 * sip, { ...front, curl: 0.6 });
      put(p, "ring", 0.055, 0.02, 0.03, 0.03, "#ffffff", { on: near, in: "over", k: 0.32, b: "#c2cfdf" });
      put(p, "box", -0.01, 0.02, 0.055, 0.058, "#ffffff", { on: near, in: "over", k: 0.28, b: "#c2cfdf" });
      put(p, "heart", -0.01, 0.015, 0.024, 0.024, "#ff5a5f", { on: near, in: "over", as: "flat" });
      put(p, "oval", -0.01, 0.073, 0.05, 0.012, "#6b3a1e", { on: near, in: "over", as: "flat" });
      if (sip < 0.5) steam(p, t, near, -0.01, 0.1);
      p.nod = 0.06 - 0.24 * sip;
      p.turn = 0.12 * way * (1 - sip);
      shut(p, sip > 0.4 || during(t, 3.5, 4.4) ? 0.05 : 1);
      p.tall = 0.035 * beat(t, 3.4, 0.9);
      if (t > 3.5) hearts1(p, t - 3.5, 0.12 * way);
    },
  },
  noodles: {
    lasts: 5,
    play: (p, t, b, near, far) => {
      const bite = 0.5 + 0.5 * wave(t, 0.5, 0.25);
      const y = chest(b) + 0.02;
      hand(p, far, 0.02, y - 0.09, 1.1, { ...front, curl: 0.3 });
      put(p, "dome", 0, y - 0.055, 0.1, 0.05, "#e8404a", { turn: 180, in: "over", b: "#ff8a7a" });
      put(p, "oval", 0, y - 0.005, 0.1, 0.022, "#fff1c4", { in: "over", b: "#e8b85a" });
      put(p, "oval", -0.035, y, 0.026, 0.012, "#ffffff", { in: "over", as: "flat" });
      put(p, "oval", -0.035, y, 0.013, 0.007, "#ffb52e", { in: "over", as: "flat" });
      const top = y + 0.03 + 0.11 * bite;
      for (const n of [-1, 0, 1, 2]) line(p, 0.03 + 0.009 * n, y, 0.03 + 0.007 * n, top, 0.0036, "#ffd97a", { in: "over", way: near === "left" ? -1 : 1, as: "flat" });
      hand(p, near, 0.17, y + 0.05 + 0.11 * bite, 0.6, grip);
      put(p, "box", -0.08, 0.035, 0.1, 0.0048, "#7a4a24", { on: near, k: 1, turn: 6, in: "over" });
      put(p, "box", -0.08, 0.02, 0.1, 0.0048, "#7a4a24", { on: near, k: 1, turn: -4, in: "over" });
      stream(t, 3, 1.8, (i, up, size) => put(p, "wave", 0.03 * (i % 3) - 0.05, y + 0.05 + 0.1 * up, 0.035 * size, 0.012, "#ffffff", { k: 3, turn: 90, as: "flat", solid: 0.5 * size }));
      p.nod = 0.16 - 0.1 * bite;
      p.lookY = -0.6;
      shut(p, bite > 0.85 ? 0.05 : 1);
    },
  },
  iceCream: {
    lasts: 4.8,
    play: (p, t, b, near, _far, way) => {
      const lick = Math.max(0, wave(t, 0.8));
      const left = 1 - 0.45 * ease(t, 0.5, 4);
      hand(p, near, 0.15 - 0.03 * lick, -b.half - 0.1, 0.25, grip);
      put(p, "cone", 0, 0.045, 0.042, 0.066, "#e8a85a", { on: near, k: 0.1, turn: 180, b: "#a8682a" });
      put(p, "oval", 0, 0.12, 0.05, 0.042, "#ff9ac8", { on: near });
      put(p, "oval", 0, 0.12 + 0.05 * left, 0.046 * left, 0.044 * left, "#8ff0d8", { on: near, b: "#3cb89a" });
      put(p, "oval", 0.004, 0.125 + 0.092 * left, 0.017, 0.017, "#ff3344", { on: near, b: "#a01020" });
      if (lick > 0.2) put(p, "oval", 0.06 * way, -b.half * 0.52, 0.026 + 0.014 * lick, 0.017, "#ff6a88", { b: "#d83a5a", in: "over", turn: 10 * way });
      p.turn = 0.16 * way;
      p.nod = 0.1 * lick;
      p.roll = 0.1 * way * lick;
      p.lookX = 0.5 * way;
      p.lookY = -0.5;
      shut(p, lick > 0.7 ? 0.2 : 1);
    },
  },
  popcorn: {
    lasts: 4.8,
    play: (p, t, b, near, far, way) => {
      const n = Math.floor(t / 1.1);
      const at = (t % 1.1) / 1.1;
      hand(p, far, 0.14, chest(b) - 0.09, 0.75, { ...front, curl: 0.3 });
      put(p, "cone", -0.1, chest(b) - 0.03, 0.075, 0.09, "#e8404a", { way, turn: 180, k: 0.7, b: "#ffffff", in: "over" });
      for (const x of [-1, 0, 1]) put(p, "box", -0.1 + 0.042 * x, chest(b) - 0.03, 0.011, 0.082, "#ffffff", { way, turn: -7 * x, as: "flat", in: "over" });
      for (let i = 0; i < 7; i++) put(p, "cloud", -0.158 + 0.02 * i, chest(b) + 0.055 + 0.014 * ((i * 2) % 3), 0.022, 0.02, "#fff6d8", { way, in: "over", b: "#e8c060", turn: 50 * i });
      // It throws one up and catches it with its mouth.
      hand(p, near, 0.17, at < 0.25 ? -0.2 : -0.08, 0.35, { ...front, curl: 0.5 });
      if (at > 0.2 && n < 4) {
        const u = clamp01((at - 0.2) / 0.62);
        if (u < 1) put(p, "cloud", 0.14 * (1 - u), -0.02 + 0.08 * u + 0.95 * u * (1 - u) - 0.13 * u, 0.026, 0.024, "#fff6d8", { way, b: "#e8c060", in: "over", turn: 400 * u });
        p.nod = -0.22 * Math.sin(Math.PI * u);
        p.lookY = 1.2 * Math.sin(Math.PI * u);
      } else p.nod = 0.08;
      p.roll = 0.05 * way;
    },
  },
  birthdayCake: {
    lasts: 5.2,
    play: (p, t, b) => {
      const y = chest(b) - 0.08;
      const blow = during(t, 2.2, 2.9);
      const out = t > 2.7;
      both(p, 0.15, y - 0.04, 0.75, { ...front, curl: 0.2 });
      put(p, "oval", 0, y - 0.085, 0.18, 0.024, "#e6ecf4", { b: "#9aa8bc" });
      put(p, "box", 0, y - 0.035, 0.135, 0.05, "#ff9ac8", { k: 0.3, b: "#d85a94" });
      for (let i = 0; i < 6; i++) put(p, "oval", -0.112 + 0.045 * i, y + 0.006, 0.025, 0.02 + 0.006 * (i % 2), "#ffffff", { b: "#e8d8e4" });
      put(p, "box", 0, y + 0.045, 0.085, 0.035, "#fff1c4", { k: 0.35, b: "#e0b86a" });
      for (let i = 0; i < 4; i++) put(p, "oval", -0.06 + 0.04 * i, y + 0.075, 0.021, 0.016, "#ff5a5f", {});
      for (const n of [-1, 0, 1]) {
        put(p, "box", 0.045 * n, y + 0.115, 0.007, 0.028, RAINBOW[(n + 1) * 2]!, { k: 0.5, b: "#ffffff", as: "stripes" });
        if (!out) flame(p, (0.045 + (blow ? 0.008 : 0)) * n, y + 0.165, blow ? 0.009 : 0.014);
        else stream(t - 2.7, 1, 1.1, (i, up, size) => i < 1 && put(p, "wave", 0.045 * n, y + 0.17 + 0.07 * up, 0.035, 0.01, "#ffffff", { k: 3, turn: 90, as: "flat", solid: 0.6 * size }));
      }
      p.nod = blow ? 0.24 : t < 2.2 && t > 1.5 ? -0.16 : 0.1;
      p.tall = blow ? -0.02 : t < 2.2 && t > 1.5 ? 0.05 : 0;
      p.lookY = out ? 0.3 : -0.6;
      p.eyes = out ? 1.15 : 1;
      shut(p, blow ? 0.15 : 1);
      if (out) confetti(p, t - 2.8, 0, 0.12);
    },
  },
  flipPancake: {
    lasts: 5.4,
    play: (p, t, b, near, _far, way) => {
      const n = Math.floor(t / 1.3);
      const u = clamp01(((t % 1.3) - 0.3) / 0.85);
      const last = n >= 2;
      const flick = beat(t % 1.3, 0.12, 0.32);
      hand(p, near, 0.24, -0.2 + 0.05 * flick * (n < 3 ? 1 : 0), 0.9, grip);
      put(p, "box", 0.02 * way, -0.2 + 0.055 * flick * (n < 3 ? 1 : 0), 0.12, 0.022, "#6a7690", { k: 0.8, b: "#20242c", as: "metal", in: "over" });
      put(p, "box", 0.02 * way, -0.184 + 0.055 * flick * (n < 3 ? 1 : 0), 0.124, 0.005, "#c8d4e2", { k: 1, in: "over" });
      put(p, "box", 0.17 * way, -0.2 + 0.055 * flick * (n < 3 ? 1 : 0), 0.05, 0.009, "#8a5a34", { k: 1, in: "over" });
      if (n < 3) {
        // The last one lands on its head.
        const goal = last ? b.half + 0.02 : -0.175;
        const high = -0.175 + (goal + 0.175) * u + 1.55 * u * (1 - u) * (last ? 0.8 : 1);
        const side = Math.abs(Math.cos(u * 3 * Math.PI));
        put(p, "oval", 0.02 * way * (1 - u), high, 0.075, 0.012 + 0.03 * (1 - side) * (u > 0 && u < 1 ? 1 : 0), "#f2b05a", { b: "#b8701f", in: "over", turn: 25 * Math.sin(6 * u) });
        p.lookY = 1.2 * Math.sin(Math.PI * u);
        p.nod = -0.12 * Math.sin(Math.PI * u);
      } else {
        put(p, "oval", 0, 1.06, 0.1, 0.03, "#f2b05a", { b: "#b8701f", on: "head", z: 0 });
        put(p, "box", 0.02, 1.26, 0.024, 0.013, "#ffe88a", { on: "head", z: 0, k: 0.4 });
        for (const x of [-0.5, 0.45]) put(p, "drop", x, 0.92, 0.012, 0.04, "#c8701a", { on: "head", z: 0, as: "flat" });
        p.lookY = 1.4;
        p.eyes = 1.15;
        p.roll = 0.05 * wave(t, 1);
      }
    },
  },
  marshmallow: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const done = ease(t, 1, 3.2);
      const eats = ease(t, 3.4, 3.9);
      const [fireX, fireY] = [0.12, chest(b) - 0.17];
      put(p, "oval", fireX, fireY + 0.05, 0.26, 0.24, "#ff8a1a", { way, as: "aura", b: "#ffb84d", solid: 0.5 });
      for (const a of [-20, 20]) put(p, "box", fireX, fireY - 0.045, 0.075, 0.013, "#7a4a24", { way, k: 0.8, turn: a, b: "#3a1e0c" });
      flame(p, fireX, fireY + 0.03, 0.045, { way });
      flame(p, fireX - 0.045, fireY + 0.005, 0.026, { way });
      flame(p, fireX + 0.05, fireY + 0.005, 0.028, { way });
      stream(t, 4, 1.2, (i, up, size) => put(p, "oval", fireX + 0.05 * (2 * chance(i) - 1), fireY + 0.08 + 0.2 * up, 0.005 * size, 0.005 * size, "#ffd84d", { way, as: "glow", in: "over" }));
      hand(p, near, 0.3 - 0.13 * eats, -0.18 + 0.05 * eats, 0.75, grip);
      const tone = `#${[1 - 0.35 * done, 0.97 - 0.5 * done, 0.92 - 0.7 * done].map((v) => Math.round(255 * v).toString(16).padStart(2, "0")).join("")}`;
      put(p, "box", 0, 0.08, 0.0045, 0.12, "#c89a64", { on: near, k: 1, turn: 8 });
      put(p, "box", -0.017, 0.19, 0.027, 0.033, tone, { on: near, k: 0.7, turn: 8 + 60 * wave(t, 0.3), in: "over" });
      p.lookX = 0.4 * way * (1 - eats);
      p.lookY = -0.6 * (1 - eats);
      p.nod = 0.08 - 0.1 * eats;
      shut(p, eats > 0.8 ? 0.05 : 1);
      p.tall = 0.03 * beat(t, 4, 0.7);
    },
  },

  // Sport and games.
  juggle: {
    lasts: 5.4,
    play: (p, t, b) => {
      const each = 1.5;
      let high = -1;
      let at = 0;
      for (let i = 0; i < 3; i++) {
        const u = t / each + i / 3;
        const way = Math.floor(u) % 2 ? 1 : -1;
        const v = u % 1;
        const x = way * (0.25 - 0.5 * v);
        const y = -0.17 + 2.1 * v * (1 - v);
        if (y > high) [high, at] = [y, x];
        put(p, "oval", x, y, 0.042, 0.042, RAINBOW[2 * i]!, { in: "over" });
        put(p, "star", x, y, 0.02, 0.02, "#ffffff", { as: "flat", in: "over", k: 0.45, turn: 300 * v, solid: 0.9 });
      }
      for (const [side, late] of [["left", 0], ["right", 0.5]] as const) {
        const up = wave(t, 2 / each, late);
        hand(p, side, 0.26 + 0.02 * wave(t, 2 / each, late + 0.25), -0.25 + 0.035 * up, -0.2, { ...front, curl: 0.25 });
      }
      p.lookX = 3 * at;
      p.lookY = 0.9;
      p.nod = -0.1;
      p.turn = 0.4 * at;
      p.lean = 0.02 * wave(t, 1 / each);
    },
  },
  barbell: {
    lasts: 5,
    play: (p, t, b) => {
      const up = ease(t, 0.9, 1.9) - ease(t, 3.6, 4.1);
      const shake = up > 0.6 ? 0.006 * wave(t, 9) : 0;
      const y = -0.2 + 0.4 * up + shake;
      both(p, 0.24, y, 0, grip);
      put(p, "box", 0, y - 0.005, 0.44, 0.01, "#dfe6ee", { k: 1, as: "metal", b: "#6a7480" });
      for (const side of [-1, 1]) {
        put(p, "box", 0.37 * side, y - 0.005, 0.024, 0.1, "#e8404a", { k: 0.6 });
        put(p, "box", 0.42 * side, y - 0.005, 0.02, 0.075, "#2f6be8", { k: 0.6 });
      }
      p.tall = -0.05 + 0.1 * up;
      p.nod = up < 0.5 ? 0.1 : -0.1;
      p.eyes = up > 0.6 ? 1.12 : 1;
      if (up > 0.05 && up < 0.95) shut(p, 0.15);
      if (t > 1.6 && t < 4) sweat(p, t, b);
      p.x = shake;
    },
  },
  spinBall: {
    lasts: 4.4,
    play: (p, t, b, near, far, way) => {
      const y = 0.17;
      hand(p, near, beside(b) + 0.015 * wave(t, 0.6), 0 + 0.01 * wave(t, 0.9), 0, pointing);
      put(p, "oval", 0, y, 0.078, 0.078, "#ff8a2a", { on: near, upright: true, in: "over", b: "#b84a08" });
      for (let i = 0; i < 3; i++) {
        const c = Math.cos(9 * t + (i * Math.PI) / 3);
        if (Math.abs(c) > 0.06) put(p, "ring", 0, y, 0.078 * Math.abs(c), 0.077, "#3a1a08", { on: near, upright: true, in: "over", k: 0.004 / (0.078 * Math.abs(c)), as: "flat" });
      }
      put(p, "box", 0, y, 0.076, 0.003, "#3a1a08", { on: near, upright: true, in: "over", as: "flat" });
      for (const n of [-1, 1]) put(p, "arc", 0.105 * n, y, 0.03, 0.004, "#ffffff", { on: near, upright: true, in: "over", k: 0.7, turn: -90 * n, as: "flat", solid: 0.4 + 0.4 * wave(t, 4) });
      if (during(t, 1.6, 2.6)) hand(p, far, beside(b) - 0.02, -0.1, 0, { curl: 1, thumb: 1 });
      p.turn = 0.25 * way;
      p.lookX = 0.8 * way;
      p.lookY = 0.7;
      p.roll = -0.08 * way;
    },
  },
  headBall: {
    lasts: 4.6,
    play: (p, t, b) => {
      const u = (t % 0.78) / 0.78;
      const fly = 4 * u * (1 - u);
      const side = 0.06 * wave(t, 0.32);
      const turn = 260 * t;
      const y = b.half + 0.05 + 0.13 * fly;
      put(p, "oval", side, y, 0.052, 0.052, "#ffffff", { b: "#b8c2d0", in: "over" });
      put(p, "gem", side, y, 0.021, 0.021, "#1b1f28", { k: 5, as: "flat", in: "over", turn });
      for (let i = 0; i < 5; i++) {
        const a = ((turn + 72 * i + 36) * Math.PI) / 180;
        put(p, "oval", side + 0.041 * Math.sin(a), y + 0.041 * Math.cos(a), 0.01, 0.01, "#1b1f28", { as: "flat", in: "over" });
      }
      const hit = beat(u, 0, 0.16) + beat(u, 0.88, 0.12);
      p.y = 0.03 * hit - 0.01;
      p.tall = 0.05 * hit - 0.02;
      p.x = 0.6 * side;
      p.nod = -0.1;
      p.lookY = 0.5 + 0.8 * fly;
      p.lookX = 4 * side;
      both(p, beside(b) + 0.03, -0.18 - 0.03 * hit, -0.5);
    },
  },
  boxing: {
    lasts: 4,
    play: (p, t, b, near, _far, way) => {
      const beats = [0.4, 0.75, 1.3, 1.6, 1.9, 2.6, 2.95];
      for (const side of ["left", "right"] as const) {
        const hit = beats.reduce((sum, at, i) => sum + ((i % 2 === 0) === (side === near) ? beat(t, at, 0.3) : 0), 0);
        const own = side === "right" ? 1 : -1;
        hand(p, side, 0.15 - 0.09 * hit, -0.17 + 0.05 * hit, 0.15, grip);
        const size = 1 + 0.55 * hit;
        put(p, "oval", 0, 0.0, 0.066 * size, 0.07 * size, "#e8404a", { on: side, in: "over", b: "#8a1220" });
        put(p, "oval", -0.045 * size, -0.005, 0.026 * size, 0.034 * size, "#ff6a6a", { on: side, in: "over", turn: 20, b: "#a01828" });
        put(p, "box", 0, -0.072 * size, 0.042, 0.02, "#ffffff", { on: side, in: "over", k: 0.4 });
        if (hit > 0.55) for (let i = 0; i < 6; i++) put(p, "sparkle", own * 0.06 + 0.12 * Math.cos(i * 1.047), -0.1 + 0.12 * Math.sin(i * 1.047), 0.03 * hit, 0.03 * hit, "#ffe14d", { as: "flat", in: "over" });
      }
      p.x = 0.02 * wave(t, 1.6);
      p.y = 0.014 * Math.abs(wave(t, 1.6));
      p.lean = 0.05 * wave(t, 1.1) * way;
      p.nod = 0.12;
      shut(p, 0.65);
    },
  },
  jumpRope: {
    lasts: 4.4,
    play: (p, t, b) => {
      const round = 2 * Math.PI * 1.45 * t;
      const low = Math.cos(round);
      p.size = 0.82;
      p.y = 0.04 + 0.075 * Math.max(0, low);
      p.tall = 0.05 * Math.max(0, low) - 0.03 * Math.max(0, -low);
      const hold = 0.31;
      const y = -0.25;
      both(p, hold, y + 0.012 * Math.sin(round), -0.35, grip);
      const k = 2.35 * low;
      put(p, "curve", 0, y - (k * (hold + 0.02)) / 2, hold + 0.02, 0.011, "#ff5a8a", { k, as: "flat", in: Math.sin(round) > 0 ? "over" : "back" });
      for (const side of ["left", "right"] as const) put(p, "box", 0, 0.0, 0.011, 0.055, "#ffe14d", { on: side, k: 0.6, turn: 90 });
      if (low > 0.75) for (const x of [-0.1, 0.1]) put(p, "cloud", 1.8 * x, -0.6, 0.035, 0.02, "#ffffff", { on: "space", as: "flat", solid: 0.5 });
      p.eyes = 1.05;
    },
  },
  hulaHoop: {
    lasts: 4.6,
    play: (p, t, b) => {
      const round = 2 * Math.PI * 1.25 * t;
      const [x, tip] = [0.05 * Math.cos(round), 9 * Math.sin(round)];
      const y = chest(b) - 0.09;
      for (const [k, layer] of [[0.42, "over"], [-0.42, "back"]] as const) {
        put(p, "curve", x, y - 0.5 * k * 0.34 * 0.1, 0.36, 0.019, "#ff5a8a", { k, in: layer, turn: tip });
        put(p, "curve", x, y - 0.5 * k * 0.34 * 0.1, 0.35, 0.006, "#ffe14d", { k, in: layer, turn: tip, as: "flat" });
      }
      p.x = -0.03 * Math.cos(round);
      p.lean = -0.09 * Math.cos(round);
      p.roll = 0.1 * Math.cos(round);
      both(p, b.wide + 0.09, 0.12 + 0.015 * wave(t, 1.25), 0.15);
      p.eyes = 1.08;
    },
  },
  surf: {
    lasts: 5,
    play: (p, t, b, _near, _far, way) => {
      const tip = wave(t, 0.42);
      p.size = 0.84;
      p.lean = 0.24 * tip;
      p.x = 0.07 * tip;
      p.y = 0.06 + 0.025 * wave(t, 0.84);
      both(p, beside(b) + 0.1, -0.09, -0.55);
      p.right.y += 0.09 * tip;
      p.left.y -= 0.09 * tip;
      put(p, "oval", 0, -0.5, 0.34, 0.034, "#ffe14d", { in: "over", b: "#ff8a2a", turn: -4 * way });
      put(p, "box", 0, -0.5, 0.31, 0.006, "#ff5a5f", { in: "over", as: "flat", turn: -4 * way });
      for (let i = 0; i < 8; i++) {
        const x = (((i / 8 + 0.16 * t * way) % 1) + 1) % 1;
        const rise = 0.035 * Math.sin(2 * Math.PI * (x * 2 - 0.5 * t));
        put(p, "oval", -0.62 + 1.24 * x, -0.66 + rise, 0.13, 0.12, i % 2 ? "#2f9be8" : "#38b6ff", { on: "space", in: "over", b: "#0f5fb0", as: "soft" });
        put(p, "cloud", -0.62 + 1.24 * x, -0.55 + rise, 0.055, 0.024, "#ffffff", { on: "space", in: "over", as: "flat", solid: 0.85 });
      }
      stream(t, 5, 0.9, (i, u, size) => put(p, "oval", -way * (0.3 + 0.16 * u), -0.5 + 0.4 * u - 0.5 * u * u + 0.05 * chance(i), 0.013 * size, 0.013 * size, "#d8f2ff", { on: "space", in: "over", as: "glass" }));
      p.eyes = 1.06;
    },
  },
  archery: {
    lasts: 5.2,
    play: (p, t, b, near, far, way) => {
      // The arrow leaves on one side, comes back on the other, and meets the apple on its head.
      const pull = ease(t, 0.5, 1.5) * (t < 1.7 ? 1 : 0);
      const y = -b.half - 0.06;
      hand(p, far, 0.36, y, 0, grip);
      put(p, "arc", 0, 0, 0.13, 0.009, "#a8622a", { on: far, upright: true, k: 1.15, turn: -90, in: "over" });
      const [tipX, tipY] = [-0.36 - 0.053, 0.119];
      const back = -0.36 - 0.053 + 0.2 * pull;
      for (const s of [-1, 1]) line(p, tipX * 1, y + s * tipY, back, y, 0.0025, "#ffffff", { way, as: "flat", in: "over" });
      hand(p, near, -0.2 + 0.22 * pull + (t > 1.7 ? 0.1 : 0), y, 0.9, { ...front, curl: 0.8 });
      const arrow = (x: number, high: number, turned: number, on: "air" | "space") => {
        const s = turned ? -1 : 1;
        line(p, x - 0.1 * s, high, x + 0.1 * s, high, 0.0045, "#e8c890", { way, on, in: "over" });
        put(p, "cone", x - 0.115 * s, high, 0.016, 0.02, "#dfe6ee", { way, on, in: "over", turn: 90 * s, as: "metal", b: "#6a7480" });
        for (const n of [-1, 1]) put(p, "leaf", x + 0.095 * s, high + 0.01 * n, 0.008, 0.026, "#ff5a5f", { way, on, in: "over", turn: 90 + 24 * n * s });
      };
      const hit = t > 3;
      if (t < 1.7) arrow(back - 0.08, y, 0, "air");
      else if (t < 2.1) arrow(-0.35 - 2 * (t - 1.7), y, 0, "space");
      const top = b.half + 0.055;
      const off = hit ? 0.55 * (t - 3) : 0;
      if (t > 2.6) arrow(hit ? off : 0.7 - 1.75 * (t - 2.6), top + (hit ? 0.5 * off - 1.1 * off * off : 0), 0, "air");
      put(p, "oval", way * off, top + (hit ? 0.5 * off - 1.1 * off * off : 0), 0.046, 0.044, "#ff3b3b", { in: "over", b: "#9a1018" });
      put(p, "leaf", way * (off + 0.012), top + 0.052 + (hit ? 0.5 * off - 1.1 * off * off : 0), 0.011, 0.022, "#3ddc84", { in: "over", turn: -40 });
      p.turn = t < 2.2 ? -0.32 * way : 0.1 * way;
      p.lookX = t < 2.2 ? -0.8 * way : t < 3 ? 0.9 * way : 0;
      p.lookY = t > 2.4 ? 0.9 : 0;
      p.eyes = t > 2.3 ? 1.2 : 1;
      if (t < 1.7) p[near === "left" ? "openLeft" : "openRight"] = 0.1;
    },
  },
  karateChop: {
    lasts: 4,
    play: (p, t, b, near, far, way) => {
      const hit = t > 1.75;
      const fall = clamp01((t - 1.75) / 0.9);
      const y = chest(b) - 0.07;
      for (const s of [-1, 1]) {
        put(p, "box", s * (0.115 + 0.04 * fall), y - 0.34 * fall * fall, 0.115, 0.03, "#d89a52", { k: 0.2, b: "#8a5420", turn: s * (hit ? -14 - 50 * fall : 0), in: "over" });
        put(p, "box", s * (0.115 + 0.04 * fall), y + 0.006 - 0.34 * fall * fall, 0.09, 0.003, "#a8682a", { as: "flat", turn: s * (hit ? -14 - 50 * fall : 0), in: "over" });
      }
      const up = ease(t, 0.7, 1.4);
      const down = clamp01((t - 1.6) / 0.14);
      hand(p, near, 0.22 - 0.19 * down, -0.08 + 0.22 * up - 0.42 * down, 0.2 + 0.75 * down, front);
      hand(p, far, 0.2, y + 0.08, 0.6, { ...front, curl: 0.9 });
      stars(p, t, 1.75, 0, y, 10, 0.24);
      p.nod = 0.1 + 0.2 * down - 0.2 * up * (1 - down);
      p.y = -0.02 * down * (t < 2.2 ? 1 : 0);
      p.lean = 0.06 * way * (up - 2 * down);
      shut(p, t < 1.5 ? 0.45 : t < 2.2 ? 0.15 : 1);
      if (t > 2.5) p.eyes = 1.1;
    },
  },
  tennis: {
    lasts: 4.6,
    play: (p, t, b, near, _far, way) => {
      const u = (t % 1.5) / 1.5;
      const swing = beat(u, 0.36, 0.3);
      const back = u < 0.36 ? ease(u, 0.05, 0.3) : 0;
      hand(p, near, 0.35 - 0.12 * swing + 0.05 * back, -0.12 + 0.03 * swing, -0.45 * back + 0.75 * swing, grip);
      put(p, "box", 0, 0.03, 0.01, 0.06, "#3a4152", { on: near, k: 0.6 });
      put(p, "oval", 0, 0.165, 0.062, 0.08, "#ffffff", { on: near, as: "flat", solid: 0.35 });
      for (const n of [-1, 0, 1]) {
        put(p, "box", 0.028 * n, 0.165, 0.002, 0.07, "#ffffff", { on: near, as: "flat", solid: 0.8 });
        put(p, "box", 0, 0.165 + 0.035 * n, 0.054, 0.002, "#ffffff", { on: near, as: "flat", solid: 0.8 });
      }
      put(p, "ring", 0, 0.165, 0.064, 0.082, "#ff5a5f", { on: near, k: 0.13 });
      // The ball comes from the far side over its head and goes back.
      const v = u < 0.5 ? u / 0.5 : 1 - (u - 0.5) / 0.5;
      const x = -0.6 + 0.88 * v;
      const y = 0.32 - 1.1 * (v - 0.45) ** 2;
      put(p, "oval", x, y, 0.03, 0.03, "#d8f23a", { way, in: "over", b: "#8aa010" });
      for (const n of [1, 2, 3]) put(p, "oval", x - 0.035 * n * (u < 0.5 ? 1 : -1), y + 0.004 * n, 0.018 - 0.004 * n, 0.018 - 0.004 * n, "#eaff9a", { way, in: "over", as: "flat", solid: 0.5 });
      if (swing > 0.7) stars(p, 0.2, 0, 0.3 * way, 0.05, 5, 0.1);
      p.lookX = 2 * x * way;
      p.lookY = 0.6;
      p.turn = 0.5 * x * way;
      p.lean = (0.08 * swing - 0.05 * back) * -way;
    },
  },
  yoyo: {
    lasts: 5,
    play: (p, t, b, near, _far, way) => {
      const trick = during(t, 2.6, 4.2);
      const a = trick ? 2 * Math.PI * ((t - 2.6) / 0.8) : 0;
      const long = trick ? 0.24 : 0.06 + 0.27 * Math.abs(wave(t, 0.55));
      hand(p, near, beside(b) + 0.02, trick ? 0.02 : 0.0 + 0.03 * wave(t, 1.1), 0, { curl: 0.9, point: 0.6 });
      const [x, y] = [long * Math.sin(a), -long * Math.cos(a)];
      put(p, "box", x / 2, y / 2, 0.0028, long / 2, "#ffffff", { on: near, upright: true, in: "over", as: "flat", turn: (a * 180) / Math.PI });
      put(p, "oval", x, y, 0.05, 0.05, "#a06bff", { on: near, upright: true, in: "over", b: "#4a1fa0" });
      put(p, "star", x, y, 0.028, 0.028, "#ffe14d", { on: near, upright: true, in: "over", k: 0.45, as: "flat", turn: 700 * t });
      p.turn = 0.2 * way;
      p.lookX = 0.8 * way;
      p.lookY = trick ? -Math.cos(a) : 0.3 - 4 * long;
      p.nod = trick ? 0 : 0.08;
    },
  },
} satisfies Record<string, Move>;

/** One heart, for something that tastes good. */
function hearts1(p: Parameters<Move["play"]>[0], t: number, x: number) {
  const u = clamp01(t / 1.2);
  put(p, "heart", x + 0.02 * Math.sin(6 * u), 0.17 + 0.12 * u, 0.035 * Math.sin(Math.PI * u), 0.035 * Math.sin(Math.PI * u), "#ff3355", { in: "over" });
}
/** Coloured paper that shoots up and floats down. */
export function confetti(p: Parameters<Move["play"]>[0], t: number, x: number, y: number, way = 1, count = 14) {
  burst(t, 0, count, 2, (i, dx, dy, out, size) =>
    put(p, i % 3 ? "box" : "oval", x + dx * 0.36 * out, y + (0.12 + 0.16 * Math.abs(dy)) * out - 0.16 * t * t, 0.014 * size, 0.009 * size, RAINBOW[i % 6]!, { way, as: "flat", in: "over", turn: 90 * i + 260 * t }));
}
