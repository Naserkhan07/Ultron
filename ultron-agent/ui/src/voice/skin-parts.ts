import { HEADS, SAMPLES } from "../../node_modules/visi-react/dist/core/parts/heads.js";
import { FINISHES, LAYERS, SHAPES, type Finish, type Layer, type Shape } from "./skin-shader";

// The parts skins are put together from: heads of other shapes than visi's
// own, and pieces such as ears, horns, hats and what floats round them.

type EyeSpots = { fx: number; fy: number; w: number; h: number };
type HeadShape = { half: number; wide: number; eyes: EyeSpots; outline: (y: number) => number };

/** A round outline: `mid` is the height of its widest place, and the powers say how square it is below and above. */
const round = (mid: number, low: number, high: number) => (y: number) => {
  const below = y < mid;
  const u = Math.min(1, below ? (mid - y) / (mid + 1) : (y - mid) / (1 - mid));
  const n = below ? low : high;
  return Math.max(0, 1 - u ** n) ** (1 / n);
};
const smooth = (from: number, to: number, v: number) => {
  const t = Math.min(1, Math.max(0, (v - from) / (to - from)));
  return t * t * (3 - 2 * t);
};

const HEAD_SHAPES = {
  ball: { half: 0.15, wide: 0.155, eyes: { fx: 0.42, fy: 0, w: 0.052, h: 0.064 }, outline: round(0, 2.1, 2.1) },
  bear: { half: 0.14, wide: 0.17, eyes: { fx: 0.42, fy: 0.02, w: 0.05, h: 0.058 }, outline: round(-0.15, 2.5, 2.3) },
  cube: { half: 0.14, wide: 0.15, eyes: { fx: 0.45, fy: 0.1, w: 0.05, h: 0.06 }, outline: round(0, 7, 7) },
  tv: { half: 0.128, wide: 0.185, eyes: { fx: 0.4, fy: 0.05, w: 0.052, h: 0.064 }, outline: round(0, 6, 6) },
  egg: { half: 0.17, wide: 0.138, eyes: { fx: 0.42, fy: -0.02, w: 0.05, h: 0.062 }, outline: round(-0.25, 2.1, 1.8) },
  pear: { half: 0.165, wide: 0.155, eyes: { fx: 0.36, fy: 0.08, w: 0.046, h: 0.058 }, outline: (y) => round(-0.42, 2.4, 1.75)(y) },
  triangle: { half: 0.15, wide: 0.175, eyes: { fx: 0.32, fy: -0.12, w: 0.044, h: 0.056 }, outline: round(-0.66, 3.4, 1.32) },
  onion: { half: 0.175, wide: 0.15, eyes: { fx: 0.4, fy: -0.28, w: 0.048, h: 0.058 }, outline: round(-0.4, 2.1, 1.28) },
  skull: {
    half: 0.155, wide: 0.15, eyes: { fx: 0.4, fy: -0.02, w: 0.078, h: 0.08 },
    outline: (y) => round(0.25, 2.2, 2.2)(Math.max(y, -0.35)) * (1 - 0.34 * smooth(-0.15, -0.5, y)) * (y < -0.35 ? Math.max(0, 1 - ((-0.35 - y) / 0.65) ** 6) ** (1 / 6) : 1),
  },
  squash: { half: 0.13, wide: 0.182, eyes: { fx: 0.36, fy: 0.12, w: 0.064, h: 0.064 }, outline: round(-0.05, 2.5, 2.5) },
  alien: { half: 0.175, wide: 0.158, eyes: { fx: 0.44, fy: 0, w: 0.078, h: 0.092 }, outline: round(0.32, 1.5, 2.2) },
  gem: {
    half: 0.16, wide: 0.165, eyes: { fx: 0.38, fy: 0.12, w: 0.046, h: 0.054 },
    outline: (y) => {
      const wide = y < 0.3 ? 0.3 + (0.7 * (y + 1)) / 1.3 : 1 - (0.42 * (y - 0.3)) / 0.7;
      return wide * Math.max(0, 1 - Math.abs(y) ** 26) ** (1 / 5);
    },
  },
  bulb: {
    half: 0.18, wide: 0.148, eyes: { fx: 0.38, fy: 0.12, w: 0.046, h: 0.058 },
    outline: (y) => (0.44 + 0.56 * smooth(-0.92, -0.12, y)) * (y > 0.2 ? round(0.2, 2, 2.05)(y) : 1) * Math.max(0, 1 - Math.max(0, -y) ** 14) ** (1 / 6),
  },
  tall: { half: 0.19, wide: 0.118, eyes: { fx: 0.46, fy: 0.12, w: 0.044, h: 0.056 }, outline: round(0, 4.5, 4.5) },
  bell: {
    half: 0.155, wide: 0.17, eyes: { fx: 0.3, fy: 0.02, w: 0.046, h: 0.058 },
    outline: (y) => (0.72 + 0.28 * smooth(-0.35, -0.9, y)) * (y > 0.1 ? round(0.1, 2, 2.2)(y) : 1) * Math.max(0, 1 - Math.max(0, -y) ** 18) ** (1 / 5),
  },
  peak: { half: 0.165, wide: 0.178, eyes: { fx: 0.28, fy: -0.3, w: 0.046, h: 0.054 }, outline: (y) => (1 - 0.68 * ((y + 1) / 2) ** 0.9) * Math.max(0, 1 - Math.abs(y) ** 16) ** (1 / 4) },
  bun: { half: 0.112, wide: 0.185, eyes: { fx: 0.34, fy: 0.02, w: 0.044, h: 0.056 }, outline: round(-0.45, 3.4, 2.1) },
  toast: {
    half: 0.15, wide: 0.165, eyes: { fx: 0.4, fy: -0.05, w: 0.046, h: 0.058 },
    outline: (y) => (0.88 + 0.12 * smooth(0.15, 0.4, y)) * (y > 0.5 ? Math.max(0, 1 - ((y - 0.5) / 0.5) ** 2.6) ** (1 / 2.6) : 1) * Math.max(0, 1 - Math.max(0, -y) ** 16) ** (1 / 5),
  },
  fruit: { half: 0.165, wide: 0.158, eyes: { fx: 0.36, fy: 0.1, w: 0.044, h: 0.056 }, outline: round(0.32, 1.75, 2.5) },
  berry: { half: 0.14, wide: 0.15, eyes: { fx: 0.4, fy: 0.02, w: 0.048, h: 0.06 }, outline: round(0.12, 2.3, 2.5) },
} satisfies Record<string, HeadShape>;

type VisiHead = "small" | "capsule" | "big" | "block" | "pebble" | "drop" | "dome" | "loaf";
export type HeadName = VisiHead | keyof typeof HEAD_SHAPES;
export type BodyName = "mountain" | "column" | "square" | "longneck" | "slight" | "shrug" | "taper";

type VisiHeads = Record<string, (typeof HEADS)["small"]>;
const heads = HEADS as unknown as VisiHeads;

/** Makes a head for a skin and gives visi's name for it. The eyes sit where the head's own do unless told otherwise. */
export function headFor(skin: string, name: HeadName, eyes: Partial<EyeSpots> = {}): string {
  const key = `skin ${skin}`;
  if (key in heads) return key;
  const own = (HEAD_SHAPES as Record<string, HeadShape>)[name];
  const base = own ? heads["big"]! : heads[name]!;
  const { wide, half } = own ?? base;
  const widths = own ? Array.from({ length: SAMPLES }, (_, i) => wide * own.outline(-1 + (2 * i) / (SAMPLES - 1))) : base.widths;
  const spots = own?.eyes ?? { fx: base.eyes.x / wide, fy: base.eyes.y / half, w: 2 * base.eyes.halfWide, h: 2 * base.eyes.halfTall };
  const { fx, fy, w, h } = { ...spots, ...eyes };
  heads[key] = {
    ...base,
    half,
    wide,
    widths,
    full: own ? widths : base.full,
    pivot: own ? -0.36 * half : base.pivot,
    eyes: { ...base.eyes, x: fx * wide, y: fy * half, halfWide: w / 2, halfTall: h / 2, tilt: 0, pill: own ? 0.35 : base.eyes.pill },
  };
  return key;
}

/** Where a piece is at a moment. A move changes this, starting from the piece itself. */
export type Spot = {
  x: number;
  y: number;
  /** Towards you, in half-widths of the head. Not a number: on the face's surface. */
  z: number;
  w: number;
  h: number;
  k: number;
  /** In radians, against the clock. */
  turn: number;
  solid: number;
  layer: number;
};
/** What a move goes by: seconds, how loud Ultron speaks from 0 to 1, and -1 for a mirrored piece. */
export type Beat = { t: number; loud: number; side: number };
export type Motion = (spot: Spot, beat: Beat) => void;

export type Piece = Omit<Spot, "layer"> & {
  shape: number;
  tone: number[];
  deep: number[];
  finish: number;
  layer: number;
  /**
   * What it moves with. Places are in half sizes of the head from its middle, or in head sizes from the neck down, or in head
   * sizes from the head's middle at rest. In "space" it stays where it is when the figure moves, and "left" and "right" are hands.
   */
  on: "head" | "body" | "air" | "space" | "left" | "right";
  /** In a hand it does not lean with it. */
  upright: boolean;
  side: number;
  /** How far it swings behind when the head moves. */
  loose: number;
  move: Motion | undefined;
};

export const rgb = (hex: string): number[] => {
  const n = parseInt(hex.length === 4 ? [...hex.slice(1)].map((c) => c + c).join("") : hex.slice(1), 16);
  return [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
};

export type Extra = {
  /** Its second colour, for its lower side, inside or stripes. Left out, a deeper shade of the first. */
  b?: string;
  k?: number;
  /** In degrees, against the clock. */
  turn?: number;
  z?: number;
  as?: Finish;
  in?: Layer;
  on?: Piece["on"];
  solid?: number;
  loose?: number;
  move?: Motion;
  upright?: boolean;
};

/** One piece: its shape, where its middle is, its half width and height, and its colour. */
export function one(shape: Shape, x: number, y: number, w: number, h: number, colour: string, extra: Extra = {}): Piece[] {
  const tone = rgb(colour);
  const on = extra.on ?? "head";
  const layer = extra.in ?? (on === "head" ? "front" : "behind");
  return [
    {
      shape: SHAPES.indexOf(shape),
      x, y, w, h,
      z: extra.z ?? (on !== "head" || layer === "back" || layer === "behind" ? 0 : NaN),
      k: extra.k ?? 0,
      turn: ((extra.turn ?? 0) * Math.PI) / 180,
      tone,
      deep: extra.b ? rgb(extra.b) : tone.map((v) => v * 0.62),
      finish: FINISHES.indexOf(extra.as ?? "soft"),
      solid: extra.solid ?? 1,
      layer: LAYERS.indexOf(layer),
      on,
      side: 1,
      loose: extra.loose ?? 0,
      move: extra.move,
      upright: extra.upright ?? false,
    },
  ];
}

/** The same on both sides. */
export const two = (...made: Parameters<typeof one>): Piece[] => {
  const [right] = one(...made);
  return [{ ...right!, x: -right!.x, turn: -right!.turn, k: -right!.k, side: -1 }, right!];
};

// Moves.
export const both = (...moves: Motion[]): Motion => (s, b) => moves.forEach((move) => move(s, b));
export const sway = (degrees = 6, speed = 1.6, late = 0): Motion => (s, { t, side }) => { s.turn += side * ((degrees * Math.PI) / 180) * Math.sin(t * speed + late); };
export const bob = (far = 0.04, speed = 1.8, late = 0): Motion => (s, { t }) => { s.y += far * Math.sin(t * speed + late); };
export const spin = (speed = 1): Motion => (s, { t, side }) => { s.turn += side * speed * t; };
export const pulse = (share = 0.1, speed = 4, late = 0): Motion => (s, { t }) => { const by = 1 + share * Math.sin(t * speed + late); s.w *= by; s.h *= by; };
export const blinkOn = (speed = 3, late = 0, least = 0.15): Motion => (s, { t }) => { s.solid *= Math.max(least, 0.5 + 0.5 * Math.sin(t * speed + late)); };
/** A quick flick now and then, as ears do. */
export const twitch = (degrees = 14, every = 3.4, late = 0): Motion => (s, { t, side }) => {
  const at = (t + late + (side < 0 ? 0.9 : 0)) % every;
  if (at < 0.5) s.turn += side * ((degrees * Math.PI) / 180) * Math.sin((at / 0.5) * Math.PI) * Math.cos(at * 24);
};
export const flap = (share = 0.35, speed = 7): Motion => (s, { t }) => { s.w *= 1 - share * (0.5 + 0.5 * Math.sin(t * speed)); };
/** Opens with the voice. */
export const talk = (open = 2.2): Motion => (s, { loud }) => { s.h *= 1 + open * loud; };
/** Round the head, behind it on the far side. */
export const orbit = (wide: number, high: number, speed: number, late = 0, lean = 0): Motion => (s, { t }) => {
  const a = t * speed + late * 2 * Math.PI;
  const x = Math.cos(a) * wide;
  s.x += x;
  s.y += Math.sin(a) * high + lean * x;
  const near = -Math.sin(a);
  s.w *= 1 + 0.22 * near;
  s.h *= 1 + 0.22 * near;
  s.layer = near > 0 ? 2 : 1;
};

const wrap = (v: number) => v - Math.floor(v);
const chance = (n: number) => wrap(Math.sin(n * 127.1 + 11.7) * 43758.5453);

export type Weather = {
  /** Head sizes a second, up or down. */
  speed: number;
  /** How far it drifts sideways, and how fast it turns. */
  drift?: number;
  spin?: number;
  /** Where it is seen: half the width, and from which height to which. */
  wide?: number;
  from?: number;
  to?: number;
};
/** Things that fall past or rise, each at its own place and size. Half of them pass behind. */
export function weather(count: number, make: (i: number) => Piece[], how: Weather): Piece[] {
  const { speed, drift = 0.15, spin: turn = 0, wide = 2.3, from = -1.7, to = 1.9 } = how;
  return Array.from({ length: count }, (_, i) => {
    const [piece] = make(i);
    const own = chance(i + 1);
    const lane = ((i + 0.5) / count) * 2 - 1;
    const size = 0.72 + 0.56 * chance(i + 31);
    const move: Motion = (s, { t }) => {
      const way = wrap(own + (t * speed * (0.8 + 0.4 * chance(i + 7))) / (to - from));
      const up = speed > 0 ? way : way;
      s.x = lane * wide + drift * Math.sin(t * (1.1 + own) + i * 2.4);
      s.y = from + (to - from) * up;
      s.turn += turn * t * (own > 0.5 ? 1 : -1) + own * 6;
      const seen = Math.min(1, 6 * Math.min(way, 1 - way));
      s.w *= size * seen;
      s.h *= size * seen;
      // Beside the head it may be in front. Before the face it is always behind.
      s.layer = i % 2 && Math.abs(s.x) > 1.15 ? 2 : 0;
    };
    return { ...piece!, on: "air" as const, z: 0, move: piece!.move ? both(move, piece!.move) : move };
  });
}
/** Lights that come and go round it. */
export function twinkles(count: number, make: (i: number) => Piece[], wide = 2.2, from = -0.9, to = 1.8, speed = 1.7): Piece[] {
  return Array.from({ length: count }, (_, i) => {
    const [piece] = make(i);
    const move: Motion = (s, { t }) => {
      const turnOf = Math.floor(t * speed * 0.32 + chance(i));
      const way = wrap(t * speed * 0.32 + chance(i));
      const a = chance(i * 3 + turnOf * 7.7) * 2 * Math.PI;
      const far = 1.25 + 0.5 * chance(i * 5 + turnOf * 3.1);
      s.x = Math.max(-wide, Math.min(wide, Math.cos(a) * far * 1.25));
      s.y = Math.max(from, Math.min(to, 0.35 + Math.sin(a) * far));
      const seen = Math.sin(way * Math.PI);
      s.w *= seen;
      s.h *= seen;
    };
    return { ...piece!, on: "air" as const, z: 0, layer: 0, move };
  });
}
/** Several alike round a middle, such as rays or petals. */
export function around(count: number, x: number, y: number, far: number, make: (i: number) => Piece[], turning = 0, from = 0, to = 360): Piece[] {
  const whole = Math.abs(to - from) >= 360;
  return Array.from({ length: count }, (_, i) => {
    const [piece] = make(i);
    const a = ((from + ((to - from) * i) / (whole ? count : count - 1)) * Math.PI) / 180;
    const move: Motion = (s, beat) => {
      const now = a + turning * beat.t;
      s.x = x + Math.sin(now) * far;
      s.y = y + Math.cos(now) * far;
      s.turn += -now;
      piece!.move?.(s, beat);
    };
    return { ...piece!, move };
  });
}
