import type { VisiStore } from "visi-react";
import { feelingsWith } from "../../node_modules/visi-react/dist/core/colours.js";
import { bodyFrom, drifting } from "../../node_modules/visi-react/dist/core/feelings.js";
import { figureFor } from "../../node_modules/visi-react/dist/core/parts/figure.js";
// The package's own component shows only still pictures when Windows'
// animation effects are off. The face is how Ultron shows what it is doing,
// so it always moves, and is drawn with the renderer itself.
import { mount, type Mounted } from "../../node_modules/visi-react/dist/core/render.js";
import type { FaceState } from "./face";
import { createMoves, type Build, type MoveName, type Pose } from "./face-moves";
import { clamp01, popped } from "./face-pose";
import { voiceLevel } from "./mouth";
import { createPainter, SEEN, type Seen } from "./skin-painter";
import { headFor, rgb } from "./skin-parts";
import { SKINS, type Skin } from "./skins";

// visi has no arms, no moves and no skins of its own. They are added here to the
// WebGL context it draws with: arms and a pose in its shader, which then draws
// the parts of the figure into pictures that skin-painter.ts dresses. The
// package's version is fixed in package.json; if its shader ever changes, the
// face is drawn without any of them.

/** Seconds each character stays, and how many of those its colours take to blend in. */
const STAYS = 5;
const BLENDS = 0.6;
/** Seconds until the last one has put its things away, and until the next has all of its own. */
const UNDRESSES = 0.22;
const DRESSES = 0.42;

const smooth = (t: number) => t * t * (3 - 2 * t);
const mix = (a: number, b: number, t: number) => a + (b - a) * t;

type Character = {
  name: string;
  figure: Parameters<VisiStore["character"]>[0];
  ramp: readonly number[];
  body: readonly number[];
  skin?: Skin;
};

/** The first characters, which wear nothing. Each has its colours from the crown of the head to the base of the body. */
const PLAIN: Character[] = (
  [
    ["visitor", ["#1c4fc4", "#2f7df0", "#58b6f2", "#3f7be6", "#5a78e0", "#3558c8"]],
    ["sprout", ["#ff5fc4", "#ff7a6b", "#e8e02a", "#ff8fa0", "#ff9d8a", "#ff8a98"]],
    ["sentinel", ["#ff3d33", "#e0201c", "#ff7050", "#d81f1a", "#f0402a", "#b8161a"]],
    ["keeper", ["#1f9a4a", "#49c46a", "#2aa866", "#5cc79a", "#3fae86", "#62c2a0"]],
    ["flame", ["#e0302a", "#ff7a2a", "#b8d43a", "#5a93c4", "#7f9fb8", "#b58fa0"]],
    ["lantern", ["#3a8df5", "#54d0f0", "#8ff0d8", "#5cb4f5", "#62a0ee", "#7ad0ea"]],
    ["warden", ["#6a2fb0", "#9a4fd0", "#7a3ab8", "#a24fb4", "#7e3aa0", "#5e2f94"]],
  ] as ["visitor", string[]][]
).map(([figure, calm]) => {
  const { ramp, body } = feelingsWith({ feelings: { calm } }).calm;
  return { name: figure, figure: { figure }, ramp, body };
});

function characterOf(skin: Skin): Character {
  const [crown, middle, chin] = skin.skin.map(rgb) as [number[], number[], number[]];
  const between = (a: number[], b: number[], t: number) => a.map((v, i) => mix(v, b[i]!, t));
  const [chest, shoulders, base] = skin.dress.map(rgb) as [number[], number[], number[]];
  const spots = skin.eyes?.[3];
  return {
    name: skin.name,
    figure: { head: headFor(skin.name, skin.head, spots) as "small", body: skin.body },
    ramp: [crown, between(crown, middle, 0.4), between(crown, middle, 0.8), between(middle, chin, 0.2), between(middle, chin, 0.6), chin].flat(),
    body: bodyFrom(chest as never, shoulders as never, base as never),
    skin,
  };
}

/** Every character Ultron can be. */
export const CHARACTERS: readonly Character[] = [...PLAIN, ...SKINS.map(characterOf)];

/** All of them in a new order, without the last one shown coming first. */
function shuffled(last?: number) {
  const order = CHARACTERS.map((_, i) => i);
  for (let i = order.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [order[i], order[j]] = [order[j]!, order[i]!];
  }
  if (order[0] === last) order.push(order.shift()!);
  return order;
}

function buildOf(state: VisiStore["state"]): Build {
  const { wide, half, eyes, top, body } = figureFor(state);
  // The body's widths run from 0.7 under its top up to the top.
  const down = 0.135;
  const width = body[Math.round((1 - down / 0.7) * (body.length - 1))]!;
  return { wide, half, eyeX: eyes.x, eyeY: eyes.y, top, shoulderX: width - 0.04, shoulderY: top - down };
}

type Rows = [x: [number, number, number], y: [number, number, number]];
/** How a pose carries the figure into the picture, and the way back. It leans, stretches and grows from `foot`, below the bust, and tips over about the middle of the picture. */
function carriedBy(p: Omit<Pose, "things">, foot: number): { to: Rows; back: Rows } {
  const [c, s] = [Math.cos(p.lean), Math.sin(p.lean)];
  const round = Math.cos(p.spin);
  // Seen from its side it is thin, but not gone.
  const thin = (p.size * (Math.sign(round) || 1) * Math.max(Math.abs(round), 0.08)) / Math.sqrt(1 + p.tall);
  const tall = p.size * (1 + p.tall);
  const [a, b, d, e] = [c * thin, s * tall, -s * thin, c * tall];
  const middle = -0.15;
  const [fc, fs] = [Math.cos(p.flip), Math.sin(p.flip)];
  const low = foot - middle;
  const rows: Rows = [
    [fc * a + fs * d, fc * b + fs * e, 0],
    [fc * d - fs * a, fc * e - fs * b, 0],
  ];
  rows[0][2] = p.x + fs * low - rows[0][1] * foot;
  rows[1][2] = p.y + middle + fc * low - rows[1][1] * foot;
  const [[xx, xy, x], [yx, yy, y]] = rows;
  const whole = xx * yy - xy * yx;
  const [ix, iy, jx, jy] = [yy / whole, -xy / whole, -yx / whole, xx / whole];
  return { to: rows, back: [[ix, iy, -ix * x - iy * y], [jx, jy, -jx * x - jy * y]] };
}

const ARMS = /* glsl */ `
const float HAND_SIZE = 1.2;
uniform vec3 uPoseTurn;   // added to the head's yaw, pitch and roll
uniform vec3 uPoseX;      // from the picture back to the figure: how x, y and 1 make the place's x
uniform vec3 uPoseY;      // and its y
uniform vec2 uPoseLook;   // added to where the eyes look, in units
uniform vec3 uPoseEyes;   // how far the left and the right eye are open, and their size
uniform vec4 uArmTop[2];  // shoulder and elbow: the left arm, then the right
uniform vec4 uArmHand[2]; // wrist, the hand's lean towards the head, how far the arm is raised
uniform vec4 uArmGrip[2]; // a fist, its first finger out, its thumb out, in front of the head
uniform float uGlass;     // a magnifying glass in the right hand
uniform vec4 uHandTone;   // a colour of the hands' own, and how much of it they have
uniform float uPales;     // how much the crown pales towards its outline

float bone(vec2 p, vec2 a, vec2 b, float ra, float rb) {
  vec2 pa = p - a, ba = b - a;
  float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
  return length(pa - ba * h) - mix(ra, rb, h);
}

// One hand in its own frame: y from the wrist to the fingertips, x away from the head. The fingers bend towards the head.
float handDistance(vec2 q, vec4 grip) {
  float d = smin(bone(q, vec2(0.0, 0.028), vec2(0.002, 0.052), 0.027, 0.033), bone(q, vec2(0.0), vec2(0.0, 0.03), 0.022, 0.026), 0.01);
  float fingers = 1.0;
  for (int i = 0; i < 4; i++) {
    float n = float(i);
    float fist = i == 0 ? grip.x * (1.0 - grip.y) : grip.x;
    float size = (i == 1 || i == 2 ? 1.0 : (i == 0 ? 0.92 : 0.78)) * (1.0 - 0.62 * fist);
    float bent = 0.1 + 0.03 * sin(uClock * 2.1 - 0.5 * n);
    // A pointing finger stands straight.
    float fan = (i == 0 ? 1.0 - 0.8 * grip.x * grip.y : 1.0) * (1.0 - 0.6 * fist);
    vec2 knuckle = vec2(-0.024 + 0.0165 * n, 0.072 - 0.0021 * n * n);
    vec2 middle = knuckle + size * 0.038 * vec2(fan * (-0.12 + 0.2 * n - bent), 1.0);
    vec2 tip = middle + size * 0.033 * vec2(fan * (-0.5 + 0.2 * n - 2.0 * bent), 0.9 - 0.7 * fist);
    fingers = min(fingers, min(bone(q, knuckle, middle, 0.0118, 0.011), bone(q, middle, tip, 0.011, 0.0092)));
  }
  // The thumb lies over a fist, unless it stands up.
  vec2 joint = mix(vec2(-0.043, 0.048), vec2(-0.03, 0.056), grip.x * (1.0 - grip.z));
  vec2 end = mix(mix(vec2(-0.052, 0.076), vec2(-0.004, 0.066), grip.x), vec2(-0.047, 0.118), grip.z);
  fingers = min(fingers, min(bone(q, vec2(-0.012, 0.024), joint, 0.015, 0.0125), bone(q, joint, end, mix(0.0125, 0.0155, grip.z), mix(0.01, 0.0135, grip.z))));
  return smin(d, fingers, 0.006);
}

float gArm; // how far the pixel is from the arm drawn last

vec4 armLayer(vec2 p, vec3 headAt, vec4 top, vec4 hand, vec4 grip, float side) {
  gArm = 1.0;
  if (hand.w < 0.02 || uFace > 0.5) return vec4(0.0);
  // Measured as a right arm: the left one is its mirror.
  vec2 m = vec2(side * p.x, p.y);
  vec2 head = vec2(side * headAt.x, headAt.y);
  vec2 shoulder = top.xy + vec2(side * uSway, -uSag);
  vec2 elbow = top.zw + 0.5 * head;
  vec2 wrist = hand.xy + head;
  float d = smin(bone(m, shoulder, elbow, 0.052, 0.036), bone(m, elbow, wrist, 0.036, 0.026), 0.03);
  vec2 q = m - wrist;
  if (dot(q, q) < 0.05) {
    float c = cos(hand.z), s = sin(hand.z);
    d = smin(d, HAND_SIZE * handDistance(vec2(c * q.x + s * q.y, -s * q.x + c * q.y) / HAND_SIZE, grip), 0.008);
  }
  gArm = d;
  float px = 1.5 / (uUnit * uZoom);
  float alpha = 1.0 - smoothstep(-px, 0.0, d);
  if (alpha <= 0.0) return vec4(0.0);
  // The arm has the body's colours and the hand the head's. The hand's edge is paler, as the head's is.
  float near_ = 1.0 - smoothstep(0.06, 0.2, length(m - wrist - vec2(0.0, 0.03)));
  float reach = shoulder.x + 0.04;
  vec3 tone = mix(bodyColour(vec2(clamp(p.x, -reach, reach), clamp(p.y, shoulder.y - 0.12, shoulder.y + 0.1))), rampAt(0.55 + 0.3 * sin(6.0 * q.y + uFlowed.y)), near_);
  tone = mix(tone, uHandTone.rgb, uHandTone.a * near_);
  float edge = smoothstep(-0.02, 0.0, d);
  tone = mix(tone, vec3(1.0), mix(0.06, 0.1, near_) + mix(0.12, 0.32, max(near_, grip.w)) * edge * edge);
  // It fades out at the bottom, as the bust does.
  alpha *= smoothstep(uBody.x - 0.42, uBody.x - 0.25, p.y) * smoothstep(0.1, 0.5, hand.w);
  return vec4(tone * alpha, alpha);
}

vec4 over(vec4 top, vec4 below) { return top + below * (1.0 - top.a); }

// Those of the two arms that are in front of the head, or those behind it. Where there is a figure they throw a soft shadow on it.
vec4 armsLayer(vec2 p, vec3 headAt, float inFront, float figure) {
  vec4 paint = vec4(0.0);
  for (int i = 0; i < 2; i++) {
    if (abs(uArmGrip[i].w - inFront) > 0.5) continue;
    vec4 one = armLayer(p, headAt, uArmTop[i], uArmHand[i], uArmGrip[i], i == 0 ? -1.0 : 1.0);
    float shadow = 0.4 * inFront * smoothstep(0.1, 0.5, uArmHand[i].w) * exp(-max(gArm, 0.0) / 0.014);
    paint = over(one, over(vec4(0.0, 0.0, 0.0, shadow * max(figure, paint.a)), paint));
  }
  if (inFront > 0.5 && uGlass > 0.02) {
    vec2 grip = uArmHand[1].xy + headAt.xy + vec2(-0.025, 0.075);
    vec2 lens = grip + vec2(-0.06, 0.1);
    float px = 1.5 / (uUnit * uZoom);
    float r = length(p - lens);
    paint = over(vec4(0.85, 0.95, 1.0, 1.0) * 0.2 * (1.0 - smoothstep(0.062 - px, 0.062, r)) * uGlass, paint);
    float frame = min(abs(r - 0.062) - 0.007, bone(p, lens + vec2(0.034, -0.057), grip, 0.008, 0.011));
    paint = over(vec4(0.93, 0.95, 0.98, 1.0) * (1.0 - smoothstep(-px, 0.0, frame)) * uGlass, paint);
  }
  return paint;
}

// A place in the figure, for a picture to keep.
vec4 stored(vec2 at) {
  vec2 share = floor(clamp(at + 0.5, 0.0, 1.0) * 65535.0 + 0.5);
  vec2 high = floor(share / 256.0);
  return vec4(high.x, share.x - 256.0 * high.x, high.y, share.y - 256.0 * high.y) / 255.0;
}
`;

/** visi's shader with arms and a pose in it, which draws into skin-painter.ts's pictures. Nothing when it is not the shader this was made for. */
function withPose(source: string) {
  const changes: [string, string][] = [
    ["precision highp float;", "#extension GL_EXT_draw_buffers : require\nprecision highp float;"],
    ["vec4 bodyLayer(vec2 p,", "vec2 gBodyAt; // where on the body the pixel is, with the body's own bend taken out\nvec4 bodyLayer(vec2 p,"],
    ["float bd = bodyDistance(bp, capY);", "float bd = bodyDistance(bp, capY);\n  gBodyAt = bp;"],
    ["void main() {", `${ARMS}\nvoid main() {\n  vec4 headLayer = vec4(0.0);\n  vec3 headFacing = vec3(0.0, 0.0, 1.0);`],
    [
      "float px = 1.0 / (uUnit * zoom);",
      /* glsl */ `float px = 1.0 / (uUnit * zoom);
  if (uFace < 0.5) {
    p = vec2(dot(uPoseX, vec3(p, 1.0)), dot(uPoseY, vec3(p, 1.0)));
    px *= min(length(uPoseX.xy), length(uPoseY.xy));
  }`,
    ],
    ["turnMatrix(uTurn);", "turnMatrix(vec3(clamp(uTurn.x + uPoseTurn.x, -0.75, 0.75), uTurn.yz + uPoseTurn.yz));"],
    ["headAlpha *= 1.0 - 0.45 * (1.0 - rooted)", "headAlpha *= 1.0 - 0.45 * uPales * (1.0 - rooted)"],
    // The eyes are drawn later.
    [EYES, ""],
    ["paint = headColor * headAlpha + paint * (1.0 - cover);", "headLayer = vec4(headColor * headAlpha, headAlpha);\n    headFacing = normal * turn;"],
    ["alpha = headAlpha + alpha * (1.0 - cover);", ""],
    [
      "gl_FragColor = vec4(paint, alpha);",
      /* glsl */ `gl_FragData[0] = vec4(paint, alpha);
  gl_FragData[1] = headLayer;
  gl_FragData[2] = stored(local.xy);
  gl_FragData[3] = vec4(0.5 + 0.5 * headFacing.xy, 0.5 + 0.5 * clamp(gBodyAt.x / max(bodyWidth(gBodyAt.y), 0.03), -1.0, 1.0), 1.0);
  gl_FragData[4] = stored(0.5 * gBodyAt); // It reaches further down than a picture can keep.
  gl_FragData[5] = armsLayer(p, headAt, 0.0, 0.0);
  gl_FragData[6] = armsLayer(p, headAt, 1.0, max(alpha, headLayer.a));`,
    ],
  ];
  if (changes.some(([from]) => source.split(from).length !== 2)) return undefined;
  return changes.reduce((text, [from, to]) => text.replace(from, () => to), source);
}
const EYES = `    if (hit && (gSpin * normal).z > 0.0) {
      float aa = 1.5 * px / eyeScale;
      vec2 left = eye(spun.xy / eyeScale - eyeLeft, -1.0, uOpen.x, aa);
      vec2 right = eye(spun.xy / eyeScale - eyeRight, 1.0, uOpen.y, aa);
      float glow = max(left.y, right.y) * uGlow * facing;
      float core = max(left.x, right.x);
      headColor = mix(headColor, vec3(1.0), clamp(glow * 0.75, 0.0, 1.0));
      headColor = mix(headColor, vec3(1.0), core);
      headAlpha = max(headAlpha, core);
    }
`;

const UNIFORMS = ["uRamp", "uPatchColor", "uFur", "uBlobs", "uPoseTurn", "uPoseX", "uPoseY", "uArmTop", "uArmHand", "uArmGrip", "uGlass", "uHandTone", "uPales"] as const;

export type FaceCanvas = Mounted & {
  /** Moves in the way that fits what Ultron is doing. */
  show: (state: FaceState) => void;
  /** You said something. */
  hear: () => void;
  /** Does one move now. */
  play: (move: MoveName) => void;
  /** Keeps to one character, or goes on changing with nothing given. */
  wear: (character?: number) => void;
};

/** Draws the face until `destroy` is called. Throws when there is no WebGL. */
export function mountFace(
  canvas: HTMLCanvasElement,
  visi: Pick<VisiStore, "state" | "character">,
  /** Called after each frame, while its picture can still be read. */
  onDrawn?: () => void,
): FaceCanvas {
  const gl = canvas.getContext("webgl", { antialias: false, premultipliedAlpha: true });
  if (!gl) throw new Error("WebGL is not available");
  const { shaderSource, drawArrays, getUniformLocation, uniform1f, uniform2f, uniform3f, uniform4f } = gl;
  const painter = createPainter(gl);

  const moves = createMoves();
  let last = performance.now();
  let clock = 0;
  // The character shown, the one before it, and how long it has been there.
  let order = shuffled();
  let now = CHARACTERS[order[0]!]!;
  let before: Character | undefined;
  let since = 0;
  let kept: number | undefined;
  let speaks = false;
  let loud = 0;
  painter.prepare(now.skin);
  visi.character(now.figure);
  let goal = buildOf(visi.state);
  let sizes = figureFor(visi.state);
  let sizesBefore = sizes;
  const build = { ...goal };
  let at: Record<(typeof UNIFORMS)[number], WebGLUniformLocation | null> | undefined;

  const seen = Object.fromEntries(SEEN.map((name) => [name, [0, 0, 0, 0]])) as unknown as Seen;
  /** visi's own numbers that are changed before they are used. */
  const own = { uFur: [0], uBlobs: [0, 0] };
  const listened = new Map<WebGLUniformLocation, { name: string; place: WebGLUniformLocation | null }>();
  /** Whether visi's shader is the one that draws into the pictures. */
  let posed = false;

  const pose = (dt: number, to: NonNullable<typeof at>) => {
    // The sizes run to a new character's as visi's own change of figure does.
    const share = 1 - Math.exp(-dt * 9);
    for (const key of Object.keys(build) as (keyof Build)[]) build[key] += (goal[key] - build[key]) * share;
    const p = moves.step(dt, build);

    gl.uniform3f(to.uPoseTurn, p.turn, -p.nod, -p.roll);
    const carried = carriedBy(p, seen.uBody[0]! - 0.45);
    gl.uniform3fv(to.uPoseX, carried.back[0]);
    gl.uniform3fv(to.uPoseY, carried.back[1]);
    gl.uniform1f(to.uGlass, p.glass);
    const top: number[] = [];
    const hand: number[] = [];
    const grip: number[] = [];
    const { shoulderX, shoulderY } = build;
    const [headX, headY] = [seen.uSway[0]! + seen.uReach[0]!, seen.uReach[1]!];
    const hands = { left: [0, 0, 0], right: [0, 0, 0] } as Record<"left" | "right", [number, number, number]>;
    for (const side of ["left", "right"] as const) {
      const arm = p[side];
      // The wrist is below the middle of the hand. Neither leaves the picture.
      const [handX, handY] = [Math.min(arm.x, 0.44), Math.min(arm.y, 0.25)];
      hands[side] = [(side === "left" ? -handX : handX) + headX, handY + headY, arm.lean];
      const x = handX + 0.085 * Math.sin(arm.lean);
      const y = handY - 0.085 * Math.cos(arm.lean);
      // The elbow hangs out and down from between the two, less the further the arm is stretched.
      const half = Math.hypot(x - shoulderX, y - shoulderY) / 2;
      const bend = 0.85 * Math.sqrt(Math.max(0.0009, 0.0324 - half * half));
      top.push(shoulderX, shoulderY, (x + shoulderX) / 2 + 0.75 * bend, (y + shoulderY) / 2 - 0.66 * bend);
      hand.push(x, y, arm.lean, arm.up);
      grip.push(arm.curl, arm.point, arm.thumb, arm.front);
    }
    gl.uniform4fv(to.uArmTop, top);
    gl.uniform4fv(to.uArmHand, hand);
    gl.uniform4fv(to.uArmGrip, grip);

    // The last one puts its things away, and then the next puts its own on.
    const leaving = before && since < UNDRESSES;
    const { skin } = leaving ? before! : now;
    const amount = !before ? 1 : leaving ? 1 - since / UNDRESSES : clamp01((since - UNDRESSES) / DRESSES);
    gl.uniform4fv(to.uHandTone, [...rgb(skin?.hand ?? "#ffffff"), skin?.hand ? amount : 0]);
    gl.uniform1f(to.uPales, skin ? 1 - amount : 1);
    gl.uniform1f(to.uFur, own.uFur[0]! * (skin ? mix(1, skin.fur ?? 0, amount) : 1));
    // Nothing grows through a hat.
    gl.uniform2f(to.uBlobs, own.uBlobs[0]! * (skin ? 1 - amount : 1), own.uBlobs[1]!);
    // It blinks while its eyes become another's.
    const blink = before ? clamp01(Math.abs(since - UNDRESSES) / 0.12) : 1;
    return {
      skin,
      amount,
      // They come one after the other, and leave together.
      grown: (place: number) => (leaving ? smooth(amount) : before ? popped(clamp01((since - UNDRESSES - 0.12 * place) / DRESSES)) : 1),
      figure: leaving ? sizesBefore : sizes,
      seen,
      turn: [Math.min(0.75, Math.max(-0.75, seen.uTurn[0]! + p.turn)), seen.uTurn[1]! - p.nod, seen.uTurn[2]! - p.roll] as const,
      carried: carried.to,
      moved: p.x,
      back: Math.cos(p.spin) < 0,
      things: p.laid,
      hands,
      edges: p.edges,
      look: [p.lookX * 0.12 * build.wide, p.lookY * 0.09 * build.half] as const,
      open: [p.openLeft * blink, p.openRight * blink] as const,
      swell: p.eyes,
      clock,
      loud,
      dt,
    };
  };

  /** Turns into another one. */
  const become = (next: Character) => {
    if (next === now) return;
    before = now;
    now = next;
    since = 0;
    sizesBefore = sizes;
    visi.character(now.figure);
    goal = buildOf(visi.state);
    sizes = figureFor(visi.state);
  };

  gl.shaderSource = (shader, source) => {
    const changed = withPose(source);
    posed ||= changed !== undefined;
    shaderSource.call(gl, shader, changed ?? source);
  };
  // visi asks for each place once and keeps it. What only the eyes go by has none
  // in the shader now, so it gets a place that stands for nothing.
  gl.getUniformLocation = (program, name) => {
    const place = getUniformLocation.call(gl, program, name);
    const key = place ?? (name in seen ? {} : null);
    if (key) listened.set(key, { name, place });
    return key;
  };
  const note = (key: WebGLUniformLocation | null, values: number[]) => {
    const { name, place } = listened.get(key ?? {}) ?? { name: "", place: key };
    if (name in seen) seen[name as keyof Seen] = values;
    else if (name in own) own[name as keyof typeof own] = values;
    return place;
  };
  gl.uniform1f = (key, x) => uniform1f.call(gl, note(key, [x]), x);
  gl.uniform2f = (key, x, y) => uniform2f.call(gl, note(key, [x, y]), x, y);
  gl.uniform3f = (key, x, y, z) => uniform3f.call(gl, note(key, [x, y, z]), x, y, z);
  gl.uniform4f = (key, x, y, z, w) => uniform4f.call(gl, note(key, [x, y, z, w]), x, y, z, w);
  let figureProgram: WebGLProgram;
  let painting = false;
  gl.drawArrays = (mode, first, count) => {
    if (painting || !posed) {
      drawArrays.call(gl, mode, first, count);
      if (!painting) onDrawn?.();
      return;
    }
    if (!at) {
      const program = (figureProgram = gl.getParameter(gl.CURRENT_PROGRAM) as WebGLProgram);
      at = Object.fromEntries(UNIFORMS.map((name) => [name, getUniformLocation.call(gl, program, name)])) as NonNullable<typeof at>;
    }
    const moment = performance.now();
    const dt = Math.min((moment - last) / 1000, 0.1);
    last = moment;
    clock += dt;
    since += dt;
    loud += ((speaks ? voiceLevel() : 0) - loud) * (1 - Math.exp(-dt * 18));
    if (kept === undefined && since >= 1) {
      // The next one is made ready while this one is there, and waited for.
      const next = CHARACTERS[order[1]!]!;
      painter.prepare(next.skin);
      if (since >= STAYS && painter.isReady(next.skin)) {
        const [shown] = order.splice(0, 1);
        if (order.length < 2) order.push(...shuffled(order[0] ?? shown));
        if (painter.works(next.skin)) become(next);
      }
    }
    const share = smooth(before ? clamp01(since / BLENDS) : 1);
    const blend = (from: readonly number[], to: readonly number[]) => to.map((value, i) => mix(from[i]!, value, share));
    // Its colours drift, but a skin's keep what they are of.
    const drift = now.skin ? 1.5 : 8;
    gl.uniform3fv(at.uRamp, drifting(blend((before ?? now).ramp, now.ramp), clock, drift, []));
    gl.uniform3fv(at.uPatchColor, drifting(blend((before ?? now).body, now.body), clock + 40, drift, []));
    const frame = pose(dt, at);
    painting = true;
    painter.begin(canvas.width, canvas.height);
    const whole = () => drawArrays.call(gl, mode, first, count);
    whole();
    painter.finish(frame, whole);
    gl.useProgram(figureProgram);
    painting = false;
    onDrawn?.();
  };

  const restore = () => {
    Object.assign(gl, { shaderSource, drawArrays, getUniformLocation, uniform1f, uniform2f, uniform3f, uniform4f });
    painter.destroy();
  };
  try {
    const drawn = mount(canvas, visi);
    if (posed && !painter.works(undefined)) throw new Error("the skins cannot be drawn");
    return {
      update: drawn.update,
      destroy: () => {
        drawn.destroy();
        restore();
      },
      show: (state) => {
        speaks = state === "speak";
        moves.show(state);
      },
      hear: moves.hear,
      play: moves.play,
      wear: (character) => {
        kept = character;
        if (character !== undefined) become(CHARACTERS[character]!);
      },
    };
  } catch (error) {
    restore();
    throw error;
  }
}
