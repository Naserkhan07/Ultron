import type { FigureName, VisiStore } from "visi-react";
import { feelingsWith } from "../../node_modules/visi-react/dist/core/colours.js";
import { drifting } from "../../node_modules/visi-react/dist/core/feelings.js";
import { figureFor } from "../../node_modules/visi-react/dist/core/parts/figure.js";
// The package's own component shows only still pictures when Windows'
// animation effects are off. The face is how Ultron shows what it is doing,
// so it always moves, and is drawn with the renderer itself.
import { mount, type Mounted } from "../../node_modules/visi-react/dist/core/render.js";
import type { FaceState } from "./face";
import { createMoves, type Build, type MoveName } from "./face-moves";

// visi has no arms and no moves of its own. Both are added here to the WebGL
// context it draws with: arms and a pose in its shader, set just before each
// frame is drawn. The package's version is fixed in package.json; if its shader
// ever changes, the face is drawn without them.

/** Seconds each character stays, and how many of those its colours take to blend in. */
const STAYS = 5;
const BLENDS = 0.6;

/** The characters, each with its colours from the crown of the head to the base of the body. */
const CHARACTERS = (
  [
    ["visitor", ["#1c4fc4", "#2f7df0", "#58b6f2", "#3f7be6", "#5a78e0", "#3558c8"]],
    ["sprout", ["#ff5fc4", "#ff7a6b", "#e8e02a", "#ff8fa0", "#ff9d8a", "#ff8a98"]],
    ["sentinel", ["#ff3d33", "#e0201c", "#ff7050", "#d81f1a", "#f0402a", "#b8161a"]],
    ["keeper", ["#1f9a4a", "#49c46a", "#2aa866", "#5cc79a", "#3fae86", "#62c2a0"]],
    ["flame", ["#e0302a", "#ff7a2a", "#b8d43a", "#5a93c4", "#7f9fb8", "#b58fa0"]],
    ["lantern", ["#3a8df5", "#54d0f0", "#8ff0d8", "#5cb4f5", "#62a0ee", "#7ad0ea"]],
    ["warden", ["#6a2fb0", "#9a4fd0", "#7a3ab8", "#a24fb4", "#7e3aa0", "#5e2f94"]],
  ] as [FigureName, string[]][]
).map(([figure, calm]) => {
  const { ramp, body } = feelingsWith({ feelings: { calm } }).calm;
  return { figure, ramp, body };
});

const smooth = (t: number) => t * t * (3 - 2 * t);
const mix = (a: number, b: number, t: number) => a + (b - a) * t;

/** The character's colours at a moment, in seconds since the face appeared. */
function coloursAt(time: number) {
  const turn = Math.floor(time / STAYS);
  const now = CHARACTERS[turn % CHARACTERS.length]!;
  const before = turn ? CHARACTERS[(turn - 1) % CHARACTERS.length]! : now;
  const share = smooth(Math.min(1, (time % STAYS) / BLENDS));
  const blend = (from: readonly number[], to: readonly number[]) => to.map((value, i) => mix(from[i]!, value, share));
  return { ramp: blend(before.ramp, now.ramp), body: blend(before.body, now.body) };
}

function buildOf(state: VisiStore["state"]): Build {
  const { wide, half, eyes, top, body } = figureFor(state);
  // The body's widths run from 0.7 under its top up to the top.
  const down = 0.135;
  const width = body[Math.round((1 - down / 0.7) * (body.length - 1))]!;
  return { wide, half, eyeX: eyes.x, eyeY: eyes.y, top, shoulderX: width - 0.04, shoulderY: top - down };
}

const ARMS = /* glsl */ `
const float HAND_SIZE = 1.2;
uniform vec3 uPoseTurn;   // added to the head's yaw, pitch and roll
uniform vec4 uPoseBody;   // the whole figure: moved across and up, leaning in radians, how much taller
uniform vec2 uPoseLook;   // added to where the eyes look, in units
uniform vec3 uPoseEyes;   // how far the left and the right eye are open, and their size
uniform vec4 uArmTop[2];  // shoulder and elbow: the left arm, then the right
uniform vec4 uArmHand[2]; // wrist, the hand's lean towards the head, how far the arm is raised
uniform vec4 uArmGrip[2]; // a fist, its first finger out, its thumb out, in front of the head
uniform float uGlass;     // a magnifying glass in the right hand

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
  float edge = smoothstep(-0.02, 0.0, d);
  tone = mix(tone, vec3(1.0), mix(0.06, 0.1, near_) + mix(0.12, 0.32, max(near_, grip.w)) * edge * edge);
  // It fades out at the bottom, as the bust does.
  alpha *= smoothstep(uBody.x - 0.42, uBody.x - 0.25, p.y) * smoothstep(0.1, 0.5, hand.w);
  return vec4(tone * alpha, alpha);
}

// Both arms, those in front of the head or those behind it, over what is already drawn.
void drawArms(vec2 p, vec3 headAt, float inFront, inout vec3 paint, inout float alpha) {
  for (int i = 0; i < 2; i++) {
    if (abs(uArmGrip[i].w - inFront) > 0.5) continue;
    vec4 one = armLayer(p, headAt, uArmTop[i], uArmHand[i], uArmGrip[i], i == 0 ? -1.0 : 1.0);
    // A soft shadow lifts it off the head and body.
    paint *= 1.0 - 0.4 * inFront * smoothstep(0.1, 0.5, uArmHand[i].w) * exp(-max(gArm, 0.0) / 0.014);
    paint = one.rgb + paint * (1.0 - one.a);
    alpha = one.a + alpha * (1.0 - one.a);
  }
  if (inFront > 0.5 && uGlass > 0.02) {
    vec2 grip = uArmHand[1].xy + headAt.xy + vec2(-0.025, 0.075);
    vec2 lens = grip + vec2(-0.06, 0.1);
    float px = 1.5 / (uUnit * uZoom);
    float r = length(p - lens);
    float inside = (1.0 - smoothstep(0.062 - px, 0.062, r)) * uGlass;
    paint = mix(paint, vec3(0.85, 0.95, 1.0), 0.2 * inside);
    alpha = max(alpha, 0.2 * inside);
    float frame = min(abs(r - 0.062) - 0.007, bone(p, lens + vec2(0.034, -0.057), grip, 0.008, 0.011));
    float drawn = (1.0 - smoothstep(-px, 0.0, frame)) * uGlass;
    paint = mix(paint, vec3(0.93, 0.95, 0.98), drawn);
    alpha = max(alpha, drawn);
  }
}
`;

/** visi's shader with arms and a pose in it, or as it was when it is not the one this was made for. */
function withPose(source: string) {
  const changes: [string, string][] = [
    ["void main() {", `${ARMS}\nvoid main() {`],
    [
      "float px = 1.0 / (uUnit * zoom);",
      /* glsl */ `float px = 1.0 / (uUnit * zoom);
  if (uFace < 0.5) {
    // It leans and stretches from below the bust.
    vec2 foot = vec2(0.0, uBody.x - 0.45);
    p -= uPoseBody.xy + foot;
    float leanC = cos(uPoseBody.z), leanS = sin(uPoseBody.z);
    p = vec2(leanC * p.x - leanS * p.y, leanS * p.x + leanC * p.y);
    p = vec2(p.x * sqrt(1.0 + uPoseBody.w), p.y / (1.0 + uPoseBody.w)) + foot;
  }`,
    ],
    ["turnMatrix(uTurn);", "turnMatrix(vec3(clamp(uTurn.x + uPoseTurn.x, -0.75, 0.75), uTurn.yz + uPoseTurn.yz));"],
    ["vec2 eyeLeft = uGaze +", "vec2 eyeLeft = uGaze + uPoseLook +"],
    ["vec2 eyeRight = uGaze +", "vec2 eyeRight = uGaze + uPoseLook +"],
    ["-1.0, uOpen.x, aa)", "-1.0, uOpen.x * uPoseEyes.x, aa)"],
    ["1.0, uOpen.y, aa)", "1.0, uOpen.y * uPoseEyes.y, aa)"],
    ["eye(spun.xy / eyeScale - eyeLeft,", "eye((spun.xy / eyeScale - eyeLeft) / uPoseEyes.z,"],
    ["eye(spun.xy / eyeScale - eyeRight,", "eye((spun.xy / eyeScale - eyeRight) / uPoseEyes.z,"],
    ["float alpha = bodyAlpha;", "float alpha = bodyAlpha;\n  drawArms(p, headAt, 0.0, paint, alpha);"],
    ["gl_FragColor = vec4(paint, alpha);", "drawArms(p, headAt, 1.0, paint, alpha);\n  gl_FragColor = vec4(paint, alpha);"],
  ];
  if (changes.some(([from]) => source.split(from).length !== 2)) return source;
  return changes.reduce((text, [from, to]) => text.replace(from, () => to), source);
}

const UNIFORMS = ["uRamp", "uPatchColor", "uPoseTurn", "uPoseBody", "uPoseLook", "uPoseEyes", "uArmTop", "uArmHand", "uArmGrip", "uGlass"] as const;

export type FaceCanvas = Mounted & {
  /** Moves in the way that fits what Ultron is doing. */
  show: (state: FaceState) => void;
  /** You said something. */
  hear: () => void;
  /** Does one move now. */
  play: (move: MoveName) => void;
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
  const { shaderSource, drawArrays } = gl;

  const moves = createMoves();
  const started = performance.now();
  let last = started;
  let shown = -1;
  let goal = buildOf(visi.state);
  const build = { ...goal };
  let at: Record<(typeof UNIFORMS)[number], WebGLUniformLocation | null> | undefined;

  const pose = (dt: number, to: NonNullable<typeof at>) => {
    // The sizes run to a new character's as visi's own change of figure does.
    const share = 1 - Math.exp(-dt * 9);
    for (const key of Object.keys(build) as (keyof Build)[]) build[key] += (goal[key] - build[key]) * share;
    const p = moves.step(dt, build);

    gl.uniform3f(to.uPoseTurn, p.turn, -p.nod, -p.roll);
    gl.uniform4f(to.uPoseBody, p.x, p.y, p.lean, p.tall);
    gl.uniform2f(to.uPoseLook, p.lookX * 0.12 * build.wide, p.lookY * 0.09 * build.half);
    gl.uniform3f(to.uPoseEyes, p.openLeft, p.openRight, p.eyes);
    gl.uniform1f(to.uGlass, p.glass);
    const top: number[] = [];
    const hand: number[] = [];
    const grip: number[] = [];
    const { shoulderX, shoulderY } = build;
    for (const arm of [p.left, p.right]) {
      // The wrist is below the middle of the hand. Neither leaves the picture.
      const x = Math.min(arm.x, 0.44) + 0.085 * Math.sin(arm.lean);
      const y = Math.min(arm.y, 0.25) - 0.085 * Math.cos(arm.lean);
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
  };

  gl.shaderSource = (shader, source) => shaderSource.call(gl, shader, withPose(source));
  gl.drawArrays = (mode, first, count) => {
    if (!at) {
      const program = gl.getParameter(gl.CURRENT_PROGRAM) as WebGLProgram;
      at = Object.fromEntries(UNIFORMS.map((name) => [name, gl.getUniformLocation(program, name)])) as NonNullable<typeof at>;
    }
    const now = performance.now();
    const time = (now - started) / 1000;
    const dt = Math.min((now - last) / 1000, 0.1);
    last = now;
    const turn = Math.floor(time / STAYS);
    if (turn !== shown) {
      shown = turn;
      visi.character({ figure: CHARACTERS[turn % CHARACTERS.length]!.figure });
      goal = buildOf(visi.state);
    }
    const { ramp, body } = coloursAt(time);
    gl.uniform3fv(at.uRamp, drifting(ramp, time, 8, []));
    gl.uniform3fv(at.uPatchColor, drifting(body, time + 40, 8, []));
    pose(dt, at);
    drawArrays.call(gl, mode, first, count);
    onDrawn?.();
  };

  const restore = () => {
    gl.shaderSource = shaderSource;
    gl.drawArrays = drawArrays;
  };
  try {
    const drawn = mount(canvas, visi);
    return {
      update: drawn.update,
      destroy: () => {
        drawn.destroy();
        restore();
      },
      show: moves.show,
      hear: moves.hear,
      play: moves.play,
    };
  } catch (error) {
    restore();
    throw error;
  }
}
