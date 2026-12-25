import type { Shape } from "./skin-shader";
import { one, type Extra, type Piece } from "./skin-parts";

// What a move is made of: the pose of the head, the body and the hands, and the
// things that are in the hands or round them.

/** The sizes of the character being drawn, in units from the middle of its head. */
export type Build = {
  /** Half the head's width and height. */
  wide: number;
  half: number;
  eyeX: number;
  eyeY: number;
  /** Where the neck meets the body. */
  top: number;
  shoulderX: number;
  shoulderY: number;
};

type Arm = {
  /** 0 down and out of sight, 1 raised. */
  up: number;
  /** The middle of the hand. x runs outwards from the middle of the body. */
  x: number;
  y: number;
  /** How far the fingers lean towards the head, in radians. */
  lean: number;
  /** 0 an open hand, 1 a fist. */
  curl: number;
  /** 1 keeps the first finger out of a fist, or the thumb. */
  point: number;
  thumb: number;
  /** 1 in front of the head, 0 behind it. */
  front: number;
};

/** Added to what the face does by itself. All zero, or one for the eyes, is at rest. */
export type Pose = {
  /** The head: to the right, down, and tipped to the right. */
  turn: number;
  nod: number;
  roll: number;
  /** The whole figure: moved, leaning to the right, and stretched. */
  x: number;
  y: number;
  lean: number;
  tall: number;
  /** Where the eyes look, -1 to 1, how far each is open, and their size. */
  lookX: number;
  lookY: number;
  openLeft: number;
  openRight: number;
  eyes: number;
  /** A magnifying glass in the right hand. */
  glass: number;
  /** Its size, and how far it is turned round like a coin and tipped over, both in radians and to the right. */
  size: number;
  spin: number;
  flip: number;
  /** 1 while it is out of sight and gets to another place at once. */
  cut: number;
  left: Arm;
  right: Arm;
  /** What it holds and what is round it. */
  things: Piece[];
};

const arm = (): Arm => ({ up: 0, x: 0, y: 0, lean: 0, curl: 0, point: 0, thumb: 0, front: 0 });
export const rest = (): Pose => ({
  turn: 0, nod: 0, roll: 0, x: 0, y: 0, lean: 0, tall: 0,
  lookX: 0, lookY: 0, openLeft: 1, openRight: 1, eyes: 1, glass: 0,
  size: 1, spin: 0, flip: 0, cut: 0,
  left: arm(), right: arm(), things: [],
});

export type Side = "left" | "right";
export type Move = {
  /** How long it lasts, in seconds. */
  lasts: number;
  /** Sets the pose `t` seconds in. `near` is a side picked at random, `far` the other one, and `way` is 1 when `near` is the right. */
  play: (p: Pose, t: number, b: Build, near: Side, far: Side, way: number) => void;
};

export const clamp01 = (v: number) => Math.min(1, Math.max(0, v));
/** Past its size and back, as something that pops up. */
export const popped = (t: number) => (t >= 1 ? 1 : t <= 0 ? 0 : 1 + 2.4 * (t - 1) ** 3 + 1.4 * (t - 1) ** 2);
/** From 0 to 1 between two moments, slow at both ends. */
export const ease = (t: number, from: number, to: number) => {
  const u = clamp01((t - from) / (to - from));
  return u * u * (3 - 2 * u);
};
/** Always the same number from 0 to 1 for a number. */
export const chance = (n: number) => {
  const v = Math.sin(n * 127.1 + 11.7) * 43758.5453;
  return v - Math.floor(v);
};
export const wave = (t: number, perSecond: number, late = 0) => Math.sin((t * perSecond - late) * 2 * Math.PI);
export const during = (t: number, from: number, to: number) => t >= from && t < to;
/** A quick there and back, `long` seconds from `at`. */
export const beat = (t: number, at: number, long = 0.4) => (during(t, at, at + long) ? Math.sin(((t - at) / long) * Math.PI) : 0);

export function hand(p: Pose, side: Side, x: number, y: number, lean = 0, how: Partial<Arm> = {}) {
  Object.assign(p[side], { up: 1, x, y, lean, curl: 0, point: 0, thumb: 0, front: 0 }, how);
}
export const both = (p: Pose, x: number, y: number, lean = 0, how: Partial<Arm> = {}) => {
  hand(p, "left", x, y, lean, how);
  hand(p, "right", x, y, lean, how);
};
export const shut = (p: Pose, open = 0) => {
  p.openLeft = open;
  p.openRight = open;
};
export const front = { front: 1 };
export const pointing = { curl: 1, point: 1 };

export const ear = (p: Pose, b: Build, side: Side, t: number) =>
  hand(p, side, b.wide + 0.055, 0.005 + 0.004 * wave(t, 0.4), 0.2 + 0.05 * wave(t, 0.35));
/** How far out a hand is when it is held beside the body. */
export const beside = (b: Build) => b.shoulderX + 0.13;
export const chest = (b: Build) => b.top - 0.13;

/**
 * Puts a thing into the pose, for this moment. Places and sizes are in units of the figure: the head's middle is at 0, its top
 * at about 0.15, and what can be seen reaches from -0.69 to 0.39 and 0.54 to each side. In a hand, `on` that side, they start
 * from the hand's middle, with x away from the head and y towards the fingertips. `way` mirrors it when it is -1.
 */
export function put(p: Pose, shape: Shape, x: number, y: number, w: number, h: number, colour: string, extra: Extra & { way?: number } = {}) {
  const way = extra.way ?? (extra.on === "left" ? -1 : 1);
  const [piece] = one(shape, x * way, y, w, h, colour, { in: "front", on: "air", ...extra, turn: (extra.turn ?? 0) * way });
  if (way < 0 && LEANING.has(shape)) piece!.k *= -1;
  p.things.push(piece!);
}
/** The shapes whose own number bends them to a side. */
const LEANING = new Set<Shape>(["horn", "tube", "leaf", "moon"]);
type Put = Extra & { way?: number };
/** A straight line from one place to another. */
export const line = (p: Pose, x1: number, y1: number, x2: number, y2: number, thick: number, colour: string, extra: Put = {}) =>
  put(p, "box", (x1 + x2) / 2, (y1 + y2) / 2, Math.hypot(x2 - x1, y2 - y1) / 2 + thick, thick, colour, { k: 1, ...extra, turn: (Math.atan2(y2 - y1, x2 - x1) * 180) / Math.PI });

/** Things that come one after the other, `count` of them within `seconds`. Each is told its way, from 0 to 1, and its size. */
export function stream(t: number, count: number, seconds: number, make: (i: number, way: number, size: number) => void) {
  for (let i = 0; i < count; i++) {
    const at = t / seconds - i / count;
    if (at < 0) continue;
    const way = at % 1;
    make(i + count * Math.floor(at), way, Math.min(1, 6 * way, 4 * (1 - way)));
  }
}
/** Things that fly off to all sides at a moment. Each is told its direction, how far it is from 0 to 1, and its size. */
export function burst(t: number, at: number, count: number, lasts: number, make: (i: number, x: number, y: number, out: number, size: number) => void) {
  const u = (t - at) / lasts;
  if (u <= 0 || u >= 1) return;
  for (let i = 0; i < count; i++) {
    const a = ((i + 0.5 * chance(i + 3)) / count) * 2 * Math.PI;
    make(i, Math.cos(a), Math.sin(a), 1 - (1 - u) ** 2.4, Math.min(1, 7 * u) * (1 - u ** 2));
  }
}

export const RAINBOW = ["#ff5a5f", "#ffa62b", "#ffe14d", "#3ddc84", "#38b6ff", "#a06bff"] as const;
/** A fist round something, before the head. */
export const grip = { front: 1, curl: 0.95 };

export const notes = (p: Pose, t: number, x: number, y: number, way = 1) =>
  stream(t, 4, 2.2, (i, up, size) =>
    put(p, i % 3 ? "note" : "sparkle", x + 0.05 * up + 0.03 * Math.sin(6 * up + 2 * i), y + 0.3 * up, 0.03 * size, 0.042 * size, RAINBOW[i % 6]!, { way, as: "flat", in: "over", turn: 14 * Math.sin(5 * up + i) }));
export const steam = (p: Pose, t: number, on: Side, x: number, y: number) =>
  stream(t, 3, 1.8, (i, up, size) => put(p, "wave", x + 0.018 * ((i % 3) - 1), y + 0.1 * up, 0.035 * size, 0.012, "#ffffff", { on, upright: true, k: 3, turn: 90, as: "flat", solid: 0.55 * size }));
export const hearts = (p: Pose, t: number, x: number, y: number, count = 4, wide = 0.12) =>
  stream(t, count, 2, (i, up, size) =>
    put(p, "heart", x + wide * (2 * chance(i) - 1) + 0.02 * Math.sin(8 * up + i), y + 0.36 * up, 0.032 * size, 0.032 * size, i % 2 ? "#ff5a8a" : "#ff3355", { in: "over", turn: 16 * Math.sin(5 * up + i) }));
export const sweat = (p: Pose, t: number, b: Build) =>
  stream(t, 3, 1.1, (i, way, size) =>
    put(p, "drop", (i % 2 ? 1 : -1) * (b.wide + 0.02 + 0.07 * way), b.half * 0.7 + 0.06 * way - 0.12 * way * way, 0.013 * size, 0.024 * size, "#7fd4ff", { b: "#2f9be8", in: "over", turn: (i % 2 ? -1 : 1) * 35 }));
export const stars = (p: Pose, t: number, at: number, x: number, y: number, count = 8, far = 0.16, colour = "#ffd84d") =>
  burst(t, at, count, 0.8, (i, dx, dy, out, size) => put(p, i % 2 ? "sparkle" : "star", x + dx * far * out, y + dy * far * out, 0.026 * size, 0.026 * size, colour, { k: 0.45, as: "flat", in: "over", turn: 40 * i }));
export const flame = (p: Pose, x: number, y: number, size: number, extra: Put = {}) => {
  put(p, "oval", x, y, 2.6 * size, 2.6 * size, "#ff8a1a", { b: "#ffc04d", as: "aura", solid: 0.6, ...extra });
  put(p, "drop", x, y, size, 1.7 * size, "#ff7a1a", { b: "#ffb52e", k: 0.35, as: "flat", ...extra });
  put(p, "drop", x, y - 0.35 * size, 0.55 * size, size, "#fff2a8", { k: 0.3, as: "flat", ...extra });
};
