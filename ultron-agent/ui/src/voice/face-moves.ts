import type { FaceState } from "./face";
import {
  beat, beside, both, chest, clamp01, during, ear, front, hand, pointing, popped, rest, shut, wave,
  type Build, type Move, type Pose, type Side,
} from "./face-pose";
import { GAMES } from "./moves-games";
import { WONDERS } from "./moves-wonders";
import { WORK } from "./moves-work";
import type { Piece } from "./skin-parts";

export type { Build, Pose } from "./face-pose";

const PLAIN = {
  // At rest, with nothing to do.
  wave: {
    lasts: 2.6,
    play: (p, t, b, near, _far, way) => {
      hand(p, near, beside(b) + 0.02, 0.03, 0.35 * wave(t, 1.7));
      p.roll = 0.1 * way;
      p.eyes = 1.08;
    },
  },
  stretch: {
    lasts: 3.4,
    play: (p, t, b) => {
      const out = Math.min(1, t / 1.2);
      both(p, b.wide + 0.12 - 0.03 * out, 0.04 + 0.16 * out, 0.1, { curl: 0.8 });
      p.tall = 0.07 * out;
      p.nod = -0.2 * out;
      shut(p, during(t, 0.8, 2.8) ? 0 : 1);
    },
  },
  yawn: {
    lasts: 3,
    play: (p, t, b, near) => {
      if (during(t, 0.4, 2.5)) hand(p, near, 0.02, -b.half * 0.55, 0.9, { ...front, curl: 0.25 });
      p.nod = -0.16 * beat(t, 0.3, 2.4);
      p.tall = 0.05 * beat(t, 0.3, 2.4);
      shut(p, during(t, 0.5, 2.4) ? 0.1 : 1);
    },
  },
  lookAround: {
    lasts: 3.8,
    play: (p, t, _b, _n, _f, way) => {
      const to = during(t, 0.2, 1.4) ? 1 : during(t, 1.6, 2.9) ? -1 : 0;
      p.turn = 0.42 * to * way;
      p.lookX = 0.9 * to * way;
      p.nod = during(t, 1.6, 2.9) ? -0.1 : 0;
    },
  },
  peek: {
    lasts: 2.8,
    play: (p, t, _b, _n, _f, way) => {
      const out = during(t, 0.1, 2.1);
      p.x = out ? 0.09 * way : 0;
      p.lean = out ? 0.13 * way : 0;
      p.turn = out ? -0.2 * way : 0;
      p.eyes = during(t, 0.6, 2) ? 1.18 : 1;
    },
  },
  hop: {
    lasts: 1.7,
    play: (p, t) => {
      const high = beat(t, 0.15, 0.4) + beat(t, 0.65, 0.4) + 0.6 * beat(t, 1.15, 0.35);
      p.y = 0.07 * high;
      p.tall = 0.08 * high - 0.04;
    },
  },
  dance: {
    lasts: 4.6,
    play: (p, t, b) => {
      const side = wave(t, 0.9);
      p.lean = 0.1 * side;
      p.x = 0.035 * side;
      p.roll = -0.14 * side;
      p.y = 0.02 * Math.abs(side);
      hand(p, "left", beside(b), -0.07 + 0.09 * side, 0.2, { curl: 0.9 });
      hand(p, "right", beside(b), -0.07 - 0.09 * side, 0.2, { curl: 0.9 });
    },
  },
  doze: {
    lasts: 5,
    play: (p, t, _b, _n, _f, way) => {
      const deep = Math.min(1, t / 2.6);
      if (t < 3.6) {
        p.nod = 0.42 * deep + 0.03 * wave(t, 0.4);
        p.roll = 0.16 * deep * way;
        p.y = -0.015 * deep;
        shut(p, t < 1.3 ? 0.5 : 0);
      } else {
        // It wakes with a start.
        p.y = 0.035 * beat(t, 3.6, 0.3);
        p.eyes = 1.22;
        p.lookX = 0.8 * wave(t, 1.2);
      }
    },
  },
  wink: {
    lasts: 1.5,
    play: (p, t, _b, near, _f, way) => {
      if (during(t, 0.3, 0.95)) p[near === "left" ? "openLeft" : "openRight"] = 0;
      p.roll = 0.14 * way;
      p.nod = 0.06;
    },
  },
  scratchHead: {
    lasts: 2.8,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, b.wide * 0.75 + 0.012 * wave(t, 3.4), b.half * 0.85, 0.9, { ...front, curl: 0.45 });
      p.roll = -0.13 * way;
      p.lookX = -0.6 * way;
      p.lookY = 0.7;
    },
  },
  shrug: {
    lasts: 2,
    play: (p, t, b, _n, _f, way) => {
      if (!during(t, 0.1, 1.6)) return;
      both(p, beside(b) + 0.05, -0.13, -0.75);
      p.tall = -0.03;
      p.roll = 0.16 * way;
      p.lookY = 0.5;
    },
  },
  rollNeck: {
    lasts: 3.2,
    play: (p, t, _b, _n, _f, way) => {
      if (t > 2.6) return;
      const round = (t / 2.6) * 2 * Math.PI;
      p.roll = 0.28 * Math.sin(round) * way;
      p.nod = 0.18 * (1 - Math.cos(round));
      shut(p, 0.1);
    },
  },
  rubEyes: {
    lasts: 2.6,
    play: (p, t, b) => {
      if (t > 2) return;
      hand(p, "left", b.eyeX + 0.02 + 0.008 * wave(t, 2.6), b.eyeY, 0.5, { ...front, curl: 0.95 });
      hand(p, "right", b.eyeX + 0.02 - 0.008 * wave(t, 2.6), b.eyeY, 0.5, { ...front, curl: 0.95 });
      shut(p);
      p.nod = 0.12;
    },
  },
  checkWatch: {
    lasts: 2.7,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, b.shoulderX * 0.5, chest(b) + 0.03, 1.25, { ...front, curl: 0.9 });
      p.nod = 0.26;
      p.turn = 0.12 * way;
      p.lookY = -0.9;
      if (during(t, 1.5, 2)) p.eyes = 1.2;
    },
  },
  salute: {
    lasts: 2,
    play: (p, t, b, near) => {
      if (during(t, 0.1, 1.4)) hand(p, near, b.wide * 0.95 + 0.02, b.eyeY + 0.075, 1.15, front);
      p.tall = 0.03;
      p.nod = -0.05;
    },
  },
  thumbsUp: {
    lasts: 2.2,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, beside(b) - 0.01, -0.09 + 0.015 * beat(t, 0.5, 0.3), 0, { curl: 1, thumb: 1 });
      p.nod = 0.1 * beat(t, 0.5, 0.4);
      p.roll = 0.08 * way;
    },
  },
  clap: {
    lasts: 2.3,
    play: (p, t, b) => {
      const apart = 0.035 + 0.05 * (0.5 + 0.5 * wave(t, 2.6));
      both(p, apart, chest(b) + 0.06, 0.15, front);
      p.y = 0.012 * Math.abs(wave(t, 1.3));
      p.eyes = 1.1;
    },
  },
  flex: {
    lasts: 2.9,
    play: (p, t, b, _n, _f, way) => {
      const tight = 0.025 * Math.abs(wave(t, 0.8));
      both(p, beside(b) - 0.02 - tight, -0.04 - tight, 0.3, { curl: 1 });
      p.turn = 0.22 * way;
      p.tall = 0.03;
    },
  },
  hum: {
    lasts: 4,
    play: (p, t) => {
      p.roll = 0.15 * wave(t, 0.75);
      p.nod = 0.07 * Math.abs(wave(t, 0.75));
      p.lean = 0.04 * wave(t, 0.75);
      shut(p);
    },
  },
  countFingers: {
    lasts: 3.2,
    play: (p, t, b, near, far, way) => {
      hand(p, near, b.shoulderX * 0.9, chest(b) + 0.08, 0.1, front);
      hand(p, far, -b.shoulderX * 0.45 + 0.018 * Math.floor(t * 1.6), chest(b) + 0.11 + 0.014 * wave(t, 1.6), 0.9, { ...front, ...pointing });
      p.nod = 0.16;
      p.turn = 0.12 * way;
      p.lookY = -0.7;
    },
  },
  peekaboo: {
    lasts: 3,
    play: (p, t, b) => {
      if (t < 1.7) {
        both(p, b.eyeX + 0.012, b.eyeY - 0.02, 0.15, front);
        p.nod = 0.08;
      } else if (t < 2.6) {
        both(p, b.wide + 0.1, 0, -0.35);
        p.eyes = 1.22;
        p.y = 0.02;
      }
    },
  },
  lookAtHand: {
    lasts: 3,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, beside(b) - 0.03, -0.08, 0.45 * wave(t, 0.45), { curl: 0.25 + 0.25 * wave(t, 0.8) });
      p.turn = 0.3 * way;
      p.lookX = 0.8 * way;
      p.lookY = -0.4;
    },
  },
  robot: {
    lasts: 3.8,
    play: (p, t, b) => {
      const step = Math.floor(t / 0.6) % 2 ? 1 : -1;
      p.turn = 0.28 * step;
      p.roll = 0.05 * step;
      hand(p, "left", beside(b), step > 0 ? 0.01 : -0.17, 0, { curl: 0.15 });
      hand(p, "right", beside(b), step > 0 ? -0.17 : 0.01, 0, { curl: 0.15 });
    },
  },
  knock: {
    lasts: 2.4,
    play: (p, t, b, near) => {
      const hit = beat(t, 0.4, 0.22) + beat(t, 0.7, 0.22) + beat(t, 1, 0.22);
      hand(p, near, b.shoulderX + 0.045 - 0.02 * hit, -0.13 + 0.03 * hit, 0.2, { ...front, curl: 1 });
      p.nod = 0.06;
      p.tall = 0.015 * hit;
      p.eyes = 1.12;
    },
  },
  crossArms: {
    lasts: 3.2,
    play: (p, t, b, _n, _f, way) => {
      hand(p, "left", -b.shoulderX * 0.45, chest(b) - 0.005, 1.35, { ...front, curl: 0.5 });
      hand(p, "right", -b.shoulderX * 0.45, chest(b) - 0.045, 1.35, { ...front, curl: 0.5 });
      p.roll = 0.12 * way;
      p.lookX = during(t, 1.2, 2.4) ? way : 0;
    },
  },
  blowKiss: {
    lasts: 2.4,
    play: (p, t, b, near, _f, way) => {
      if (t < 1) hand(p, near, 0.03, -b.half * 0.5, 0.7, front);
      else if (t < 1.9) hand(p, near, beside(b), -0.06, -0.5);
      shut(p, during(t, 0.3, 1) ? 0.1 : 1);
      p.roll = 0.1 * way;
    },
  },
  rollEyes: {
    lasts: 2,
    play: (p, t, _b, _n, _f, way) => {
      if (t > 1.5) return;
      const round = (t / 1.5) * Math.PI;
      p.lookX = -Math.cos(round) * way * 1.1;
      p.lookY = Math.sin(round) * 1.5;
      p.nod = -0.08 * Math.sin(round);
    },
  },
  headphones: {
    lasts: 3.8,
    play: (p, t, b) => {
      both(p, b.wide + 0.02, 0.01, 0.5, { curl: 0.3 });
      p.nod = 0.13 * Math.abs(wave(t, 0.95));
      p.y = -0.01 * Math.abs(wave(t, 0.95));
      shut(p, during(t, 0.4, 3.4) ? 0 : 1);
    },
  },

  // Listening to you.
  cupEar: {
    lasts: 5.5,
    play: (p, t, b, near, _f, way) => {
      ear(p, b, near, t);
      p.turn = -0.16 * way;
      p.roll = 0.1 * way;
    },
  },
  cupEarLeaning: {
    lasts: 4.5,
    play: (p, t, b, near, _f, way) => {
      ear(p, b, near, t);
      p.lean = 0.09 * way;
      p.x = 0.03 * way;
      p.turn = -0.2 * way;
      p.eyes = 1.06;
    },
  },
  cupBothEars: {
    lasts: 4.5,
    play: (p, t, b) => {
      ear(p, b, "left", t);
      ear(p, b, "right", t + 0.4);
      p.eyes = 1.1;
    },
  },
  cupEarNodding: {
    lasts: 4,
    play: (p, t, b, near, _f, way) => {
      ear(p, b, near, t);
      p.nod = 0.15 * (beat(t, 0.9, 0.45) + beat(t, 1.4, 0.45) + beat(t, 3, 0.5));
      p.roll = 0.07 * way;
    },
  },
  listenClosely: {
    lasts: 4,
    play: (p, t, b, near, far, way) => {
      ear(p, b, near, t);
      hand(p, far, b.shoulderX * 0.3, -b.half - 0.005, 0.7, { ...front, curl: 0.8 });
      p.roll = -0.1 * way;
      p.nod = 0.05;
    },
  },

  // Thinking about the answer.
  holdChin: {
    lasts: 4,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, 0.035, -b.half - 0.005 + 0.004 * wave(t, 0.6), 0.6, { ...front, curl: 0.8, point: 0.7 });
      p.roll = 0.08 * way;
    },
  },
  tapTemple: {
    lasts: 3,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, b.wide + 0.05 - 0.016 * Math.max(0, wave(t, 2)), b.half * 0.45, 0.95, { ...front, ...pointing });
      p.roll = -0.08 * way;
    },
  },
  ponder: {
    lasts: 3.6,
    play: (p, t, _b, _n, _f, way) => {
      p.turn = 0.25 * wave(t, 0.28) * way;
      p.lean = 0.05 * wave(t, 0.28) * way;
      p.nod = -0.08;
    },
  },
  drumFingers: {
    lasts: 3,
    play: (p, t, b, near) => {
      hand(p, near, b.shoulderX * 0.6, chest(b) + 0.01, 0.9, { ...front, curl: 0.4 + 0.3 * wave(t, 3) });
      p.nod = -0.05;
    },
  },
  idea: {
    lasts: 2.2,
    play: (p, t, b, near) => {
      if (t < 0.5) p.nod = 0.1;
      else {
        hand(p, near, b.wide + 0.1, 0.1, 0, pointing);
        p.eyes = 1.18;
        p.y = 0.03 * beat(t, 0.5, 0.35);
      }
    },
  },

  // Speaking.
  explain: {
    lasts: 3.2,
    play: (p, t, b, _n, _f, way) => {
      both(p, beside(b) + 0.015 * wave(t, 0.9), -0.15 + 0.03 * wave(t, 0.9), -0.4);
      p.lean = 0.03 * wave(t, 0.45) * way;
    },
  },
  makePoint: {
    lasts: 2.6,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, beside(b) - 0.03, -0.02 + 0.03 * wave(t, 1.5), 0.1 * wave(t, 1.5), pointing);
      p.roll = 0.06 * way;
      p.nod = 0.05 * Math.max(0, wave(t, 1.5));
    },
  },
  offerHand: {
    lasts: 2.6,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, beside(b) + 0.04, -0.14 + 0.015 * wave(t, 0.8), -0.8);
      p.turn = 0.14 * way;
      p.lean = 0.04 * way;
    },
  },
  oneThenOther: {
    lasts: 3.2,
    play: (p, t, b, near, far, way) => {
      const first = t < 1.5;
      hand(p, first ? near : far, beside(b) + 0.02, -0.1, -0.35);
      p.turn = (first ? 0.15 : -0.15) * way;
    },
  },
  handOnHeart: {
    lasts: 2.6,
    play: (p, _t, b, near, _f, way) => {
      hand(p, near, 0.02, chest(b) + 0.015, 1, front);
      p.roll = 0.1 * way;
      p.nod = 0.06;
    },
  },
  size: {
    lasts: 2.8,
    play: (p, t, b) => {
      both(p, 0.07 + 0.09 * Math.min(1, t / 1.4), chest(b) + 0.06, 0, front);
      p.nod = 0.06;
    },
  },

  // Working on a task.
  type: {
    lasts: 4.2,
    play: (p, t, b) => {
      hand(p, "left", 0.075 + 0.018 * wave(t, 0.7), chest(b) + 0.02 + 0.014 * wave(t, 4.1), 0.35, { ...front, curl: 0.45 + 0.2 * wave(t, 4.1) });
      hand(p, "right", 0.075 + 0.018 * wave(t, 0.6, 0.3), chest(b) + 0.02 + 0.014 * wave(t, 3.7, 0.5), 0.35, { ...front, curl: 0.45 + 0.2 * wave(t, 3.7, 0.5) });
      p.nod = 0.2;
      p.lookX = 0.5 * wave(t, 0.5);
      p.lookY = -0.7;
    },
  },
  pressButtons: {
    lasts: 3.4,
    play: (p, t, b, near, _f, way) => {
      const n = Math.floor(t / 0.75);
      const x = [0.02, 0.1, -0.02, 0.07, 0.03][n % 5]!;
      const push = beat(t % 0.75, 0.35, 0.28);
      hand(p, near, b.shoulderX + x, -0.08 - 0.05 * (n % 2) + 0.025 * push, 0.15, { ...front, ...pointing });
      p.turn = 0.16 * way;
      p.lookX = 0.6 * way;
      p.lookY = -0.3;
    },
  },
  write: {
    lasts: 3.8,
    play: (p, t, b, near, _f, way) => {
      const line = (t % 1.9) / 1.9;
      hand(p, near, b.shoulderX * 0.2 + 0.13 * (way > 0 ? line : 1 - line), chest(b) + 0.03 + 0.008 * wave(t, 4.5), 0.5, { ...front, curl: 0.85, point: 0.5 });
      p.nod = 0.24;
      p.lookX = (line - 0.5) * 1.2;
      p.lookY = -0.8;
    },
  },
  conduct: {
    lasts: 3.6,
    play: (p, t, b) => {
      hand(p, "left", beside(b) + 0.03 * wave(t, 0.8), -0.06 + 0.07 * wave(t, 1.6), 0.2, pointing);
      hand(p, "right", beside(b) - 0.03 * wave(t, 0.8), -0.06 + 0.07 * wave(t, 1.6, 0.25), 0.2, pointing);
      p.roll = 0.07 * wave(t, 0.8);
    },
  },
  drag: {
    lasts: 3,
    play: (p, t, b, near, _f, way) => {
      const at = Math.min(1, Math.max(0, (t - 0.5) / 1.4));
      hand(p, near, beside(b) + 0.04 - 0.2 * at, -0.1 + 0.04 * Math.sin(at * Math.PI), 0.1, { ...front, curl: during(t, 0.35, 2.1) ? 0.9 : 0.1 });
      p.turn = (0.22 - 0.3 * at) * way;
      p.lookX = (0.8 - 1.2 * at) * way;
    },
  },
  wipeBrow: {
    lasts: 2.3,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, b.wide * (1 - 1.3 * Math.min(1, t / 1.3)), b.half * 0.62, 1.2, front);
      shut(p, during(t, 0.4, 1.5) ? 0.1 : 1);
      p.roll = 0.09 * way;
    },
  },

  // Looking at the screen.
  shadeEyes: {
    lasts: 4,
    play: (p, t, b, near) => {
      hand(p, near, b.wide * 0.55, b.eyeY + 0.085, 1.4, front);
      p.turn = 0.34 * wave(t, 0.28);
      p.lookX = 0.8 * wave(t, 0.28);
      p.lean = 0.04 * wave(t, 0.28);
    },
  },
  magnify: {
    lasts: 4.6,
    play: (p, t, b) => {
      p.glass = 1;
      hand(p, "right", b.eyeX + 0.041 + 0.015 * wave(t, 0.35), b.eyeY - 0.103 + 0.01 * wave(t, 0.5), 0.55, { ...front, curl: 1 });
      p.openLeft = 0.55;
      p.nod = 0.07;
      p.lookX = 0.7 * wave(t, 0.35);
      p.turn = 0.12 * wave(t, 0.35);
    },
  },
  readLines: {
    lasts: 4.8,
    play: (p, t) => {
      const line = (t % 1.2) / 1.2;
      p.lookX = -1 + 2 * Math.min(1, line / 0.85);
      p.lookY = 0.8 - 0.45 * Math.floor(t / 1.2);
      p.turn = 0.12 * p.lookX;
      p.nod = -0.07 * p.lookY;
    },
  },
  binoculars: {
    lasts: 3.8,
    play: (p, t, b) => {
      both(p, b.eyeX + 0.08, b.eyeY - 0.01, 0.3, { ...front, curl: 0.75 });
      p.turn = 0.3 * wave(t, 0.26);
      p.eyes = 1.16;
    },
  },
  leanIn: {
    lasts: 3,
    play: (p, t) => {
      if (t > 2.4) return;
      p.nod = 0.12;
      p.tall = 0.04;
      p.y = -0.02;
      shut(p, 0.6);
      p.lookX = 0.7 * wave(t, 0.5);
    },
  },
  pointAtScreen: {
    lasts: 3,
    play: (p, t, b, near, _f, way) => {
      const down = Math.min(1, t / 2);
      hand(p, near, beside(b) - 0.01, -0.05 * down, 0.25, pointing);
      p.turn = 0.28 * way;
      p.lookX = 0.9 * way;
      p.lookY = 0.4 - 0.4 * down;
    },
  },

  // Asking you, and how it went.
  raiseHand: {
    lasts: 3.2,
    play: (p, t, b, near, _f, way) => {
      hand(p, near, b.wide + 0.1, 0.09 + 0.01 * wave(t, 0.9), 0.06 * wave(t, 0.9));
      p.roll = 0.1 * way;
      p.eyes = 1.1;
    },
  },
  pleadingHands: {
    lasts: 3,
    play: (p, t, b) => {
      both(p, 0.024, chest(b) + 0.07, 0.12, front);
      p.nod = 0.08;
      p.roll = 0.08 * wave(t, 0.4);
      p.eyes = 1.15;
    },
  },
  cheer: {
    lasts: 2,
    play: (p, t, b) => {
      both(p, b.wide + 0.1, 0.1 + 0.03 * wave(t, 2.4), 0.1, { curl: 1 });
      p.y = 0.045 * Math.abs(wave(t, 1.2));
      p.eyes = 1.12;
    },
  },
  facepalm: {
    lasts: 2.6,
    play: (p, _t, b, near, _f, way) => {
      hand(p, near, 0.015, b.eyeY - 0.01, 0.35, front);
      p.nod = 0.28;
      p.roll = 0.06 * way;
      shut(p);
    },
  },
} satisfies Record<string, Move>;

/** Every move Ultron can make. */
export const MOVES = { ...PLAIN, ...GAMES, ...WONDERS, ...WORK };
export type MoveName = keyof typeof MOVES;

const IDLE: MoveName[] = [
  "wave", "stretch", "yawn", "lookAround", "peek", "hop", "dance", "doze", "wink", "scratchHead", "shrug", "rollNeck", "rubEyes",
  "checkWatch", "salute", "thumbsUp", "clap", "flex", "hum", "countFingers", "peekaboo", "lookAtHand", "robot", "knock",
  "crossArms", "blowKiss", "rollEyes", "headphones",
  ...(Object.keys({ ...GAMES, ...WONDERS }) as MoveName[]),
];
const EARS: MoveName[] = ["cupEar", "cupEarLeaning", "cupBothEars", "cupEarNodding", "listenClosely", "earTrumpet", "soundWaves", "tinCan"];

/** What it does in each state, and the shortest and longest rest between two moves in seconds. */
export const PLAYS: Record<FaceState, { moves: MoveName[]; rest: [number, number] }> = {
  idle: { moves: IDLE, rest: [0.8, 2.4] },
  listen: { moves: EARS, rest: [0, 0] },
  think: { moves: ["holdChin", "tapTemple", "ponder", "drumFingers", "scratchHead", "idea", "countFingers", "lightBulb", "thoughtCloud", "scales", "connectDots", "flipPages"], rest: [0.2, 0.8] },
  speak: { moves: ["explain", "makePoint", "offerHand", "oneThenOther", "handOnHeart", "size", "shrug", "countFingers", "megaphone", "speechBubble", "barChart", "drawInAir"], rest: [0.2, 1] },
  tool: { moves: ["type", "pressButtons", "write", "conduct", "drag", "wipeBrow", "laptop", "holoPanels", "hammer", "gears", "stampPapers"], rest: [0, 0.3] },
  look: { moves: ["shadeEyes", "magnify", "readLines", "binoculars", "leanIn", "pointAtScreen", "radar", "takePhoto", "flashlight"], rest: [0, 0.3] },
  ask: { moves: ["raiseHand", "pleadingHands", "questionSign"], rest: [0.5, 1.2] },
  wake: { moves: ["wave"], rest: [2, 3] },
  success: { moves: ["cheer", "thumbsUp", "clap", "trophy", "bigCheck", "partyPopper"], rest: [2, 3] },
  error: { moves: ["facepalm", "shrug", "rainCloud", "shortCircuit"], rest: [1.5, 3] },
};

/** Seconds without a word from you before it fills the wait with its idle moves, in between listening. */
const QUIET = 9;

/** Seconds until the things of a move are there, are gone at its end, and are gone when something else comes up. */
const COMES = 0.3;
const GOES = 0.22;
const DROPS = 0.16;
/** Half a turn is as far as it turns back: whole turns are done with. */
const unwound = (from: number, to: number) => from - 2 * Math.PI * Math.round((from - to) / (2 * Math.PI));

/** Picks moves that fit what Ultron is doing, and runs from one to the next without a jump. */
export function createMoves(random = Math.random) {
  const pose = rest();
  let state: FaceState = "idle";
  let name: MoveName | undefined;
  let near: Side = "right";
  let time = 0;
  let wait = 1;
  let quiet = 0;
  let lately: MoveName[] = [];
  // The things of the move, and those of one that was broken off.
  let held: { piece: Piece; grown: number }[] = [];
  let dropped: typeof held = [];
  let dropping = 0;

  const start = (next: MoveName) => {
    dropped = held;
    dropping = 1;
    held = [];
    name = next;
    time = 0;
    near = random() < 0.5 ? "left" : "right";
    lately = [...lately.slice(-90), next];
  };
  const pick = () => {
    const last = lately[lately.length - 1];
    const bored = state === "listen" && quiet > QUIET && !(last && IDLE.includes(last));
    const among = bored ? IDLE : PLAYS[state].moves;
    // None of the last few again: half of a short list, sixty of the idle ones.
    const keep = Math.min(60, Math.floor(among.length * (among.length > 20 ? 0.75 : 0.5)));
    const used = keep ? lately.filter((n) => among.includes(n)).slice(-keep) : [];
    const free = among.filter((n) => !used.includes(n));
    start(free[Math.floor(random() * free.length)]!);
  };

  return {
    show(next: FaceState) {
      if (next === state) return;
      state = next;
      quiet = 0;
      pick();
    },
    /** You said something: it listens again at once. */
    hear() {
      quiet = 0;
      if (state === "listen" && !(name && EARS.includes(name))) pick();
    },
    /** Does one move now. */
    play: start,
    /** The pose `dt` seconds on. */
    step(dt: number, build: Build) {
      quiet += dt;
      time += dt;
      if (name && time >= MOVES[name].lasts) {
        name = undefined;
        held = [];
        const [least, most] = PLAYS[state].rest;
        wait = least + random() * (most - least);
      }
      if (!name && (wait -= dt) <= 0) pick();

      const goal = rest();
      for (const side of ["left", "right"] as const) {
        goal[side].x = build.shoulderX + 0.02;
        goal[side].y = build.shoulderY - 0.24;
        goal[side].front = pose[side].front;
      }
      if (name) (MOVES[name] as Move).play(goal, time, build, near, near === "left" ? "right" : "left", near === "right" ? 1 : -1);
      const there = name ? popped(time / COMES) * clamp01((MOVES[name].lasts - time) / GOES) : 0;
      held = goal.things.map((piece) => ({ piece, grown: there }));
      dropping = Math.max(0, dropping - dt / DROPS);
      const laid = dropping ? [...dropped.map(({ piece, grown }) => ({ piece, grown: grown * dropping })), ...held] : held;

      pose.spin = unwound(pose.spin, goal.spin);
      pose.flip = unwound(pose.flip, goal.flip);
      // Everything runs after its goal, so one move melts into the next.
      const follow = (now: Record<string, unknown>, to: Record<string, unknown>, rate: number) => {
        const share = goal.cut ? 1 : 1 - Math.exp(-dt * rate);
        for (const key of Object.keys(now)) {
          const value = now[key];
          if (typeof value === "number") now[key] = value + ((to[key] as number) - value) * share;
        }
      };
      follow(pose, goal, 13);
      for (const side of ["left", "right"] as const) {
        follow(pose[side], goal[side], 12);
        pose[side].front = goal[side].front;
      }
      // Things and figures that leave the picture run out at its edges.
      const strays = Math.abs(pose.x) + Math.max(0, -pose.y) + Math.abs(Math.sin(pose.flip / 2)) + Math.max(0, pose.size - 1);
      const edges = clamp01(Math.max(5 * strays - 0.5, laid.length ? laid[laid.length - 1]!.grown : 0));
      return { ...pose, laid, edges };
    },
  };
}
