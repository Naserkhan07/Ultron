import { figureFor, headWidthAt } from "../../node_modules/visi-react/dist/core/parts/figure.js";
import { rgb, type Piece, type Spot } from "./skin-parts";
import { COPY, dressIn, EDGES, eyesOf, LAYERS, PIECE, PIECE_CORNERS, SHAPES, WHOLE, type EyeKind, type Layer, type Surface } from "./skin-shader";
import type { Cover, Skin } from "./skins";

// Draws the figure in its skin. visi draws the bare figure into the pictures
// below, all at once. They are then put on the canvas one after another, each
// dressed by a small shader, with the pieces of the skin between them.

/** What the figure's shader draws, in the order of its outputs. */
const PICTURES = ["body", "head", "headPlaces", "facing", "bodyPlaces", "armsBehind", "armsBefore"] as const;
type Picture = (typeof PICTURES)[number];

/** visi keeps its own table of outlines here. */
const OUTLINE_UNIT = 0;
const unitOf = (picture: Picture) => 1 + PICTURES.indexOf(picture);

/** Numbers for each corner of a piece: its place, and four times four that say what it is. */
const CORNER = 18;
/** The most pieces drawn at once: a skin's and the things of a move. */
const MOST = 96;

/** visi's own numbers for the frame, by their names in its shader. */
export const SEEN = [
  "uUnit", "uLift", "uZoom", "uHead", "uRange", "uBody", "uEye", "uPill", "uEyeSize", "uEyeForm", "uLids", "uOpen", "uGaze", "uGlow",
  "uTurn", "uReach", "uSway", "uTall", "uWide", "uSag",
] as const;
export type Seen = Record<(typeof SEEN)[number], readonly number[]>;

export type Frame = {
  skin: Skin | undefined;
  /** How much of the skin is on, from 0 to 1. */
  amount: number;
  /** The size each piece has while they come or go, by how far down the list it is. */
  grown: (place: number) => number;
  figure: ReturnType<typeof figureFor>;
  seen: Seen;
  /** How the moves turn the head and carry the figure: how a place's x, y and 1 make its new x, and its new y. */
  turn: readonly [number, number, number];
  carried: readonly [x: readonly [number, number, number], y: readonly [number, number, number]];
  /** How far it has moved across, and whether its back is to be seen. */
  moved: number;
  back: boolean;
  /** What the move has in the hands and round the figure, and the size of each while they come or go. */
  things: readonly { piece: Piece; grown: number }[];
  /** The middle of the left and the right hand, and how far each leans towards the head. */
  hands: Record<"left" | "right", readonly [number, number, number]>;
  /** How much the picture runs out towards its edges. */
  edges: number;
  /** Where the eyes look, how far the left and the right one are open, and their size. */
  look: readonly [number, number];
  open: readonly [number, number];
  swell: number;
  clock: number;
  loud: number;
  dt: number;
};

/** The way visi's shader turns a point of the head, as it lands on the screen. */
function turnedBy([yaw, pitch, roll]: readonly [number, number, number]) {
  const [cy, sy, cp, sp, cr, sr] = [Math.cos(yaw), -Math.sin(yaw), Math.cos(pitch), -Math.sin(pitch), Math.cos(roll), Math.sin(roll)];
  // The columns of roll * yaw * pitch.
  const turn = (x: number, y: number, z: number) => {
    const [a, c] = [cy * x + sy * z, -sy * x + cy * z];
    return [cr * a - sr * y, sr * a + cr * y, c] as const;
  };
  const across = turn(1, 0, 0);
  const up = turn(0, cp, -sp);
  const out = turn(0, sp, cp);
  return (x: number, y: number, z: number): [number, number] => [across[0] * x + across[1] * y + across[2] * z, up[0] * x + up[1] * y + up[2] * z];
}

/** How far a piece reaches from its middle, across and up. */
function reachOf(shape: number, w: number, h: number, k: number): [number, number] {
  switch (SHAPES[shape]) {
    case "horn":
    case "tube":
      return [w + Math.abs(k) * h, h + 0.8 * w];
    case "curve":
      return [w, h + 0.5 * Math.abs(k) * w];
    case "leaf":
    case "drop":
      return [w * (1 + Math.abs(k)), h];
    case "star":
    case "moon":
    case "flake":
      return [1.1 * w, 1.1 * w];
    case "arc":
      return [w + h, w + h];
    case "wave":
      return [w, h + 0.01];
    default:
      return [1.32 * w, 1.1 * h];
  }
}

const mix = (a: number, b: number, t: number) => a + (b - a) * t;
const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));

type Program = { program: WebGLProgram; shaders: WebGLShader[]; at?: Record<string, WebGLUniformLocation | null>; failed?: boolean };

/** Throws when the graphics card cannot draw into several pictures at once. */
export function createPainter(gl: WebGLRenderingContext) {
  const several = gl.getExtension("WEBGL_draw_buffers");
  if (!several || gl.getParameter(several.MAX_DRAW_BUFFERS_WEBGL) < PICTURES.length) throw new Error("the skins need WEBGL_draw_buffers");
  // Shaders are then built beside the drawing and it can be asked whether they are ready.
  const beside = gl.getExtension("KHR_parallel_shader_compile");
  // face-canvas.ts listens in on these to see what visi sets.
  const [locate, sourceOf] = [gl.getUniformLocation.bind(gl), gl.shaderSource.bind(gl)];

  const programs = new Map<string, Program>();
  const build = (name: string, vertex: string, fragment: () => string): Program => {
    const known = programs.get(name);
    if (known) return known;
    const program = gl.createProgram()!;
    const shaders = ([[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment()]] as const).map(([type, text]) => {
      const shader = gl.createShader(type)!;
      sourceOf(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      return shader;
    });
    // visi's own triangle over the whole picture is at 0.
    ["aCorner", "aSpot", "aAt", "aOf", "aTone", "aDeep"].forEach((corner, i) => gl.bindAttribLocation(program, i, corner));
    gl.linkProgram(program);
    const made = { program, shaders };
    programs.set(name, made);
    return made;
  };
  const dressing = (kind: Surface) => build(`surface ${kind}`, WHOLE, () => dressIn(kind));
  const eyeing = (kind: EyeKind) => build(`eyes ${kind}`, WHOLE, () => eyesOf(kind));
  const copying = build("copy", WHOLE, () => COPY);
  const piecing = build("piece", PIECE_CORNERS, () => PIECE);
  const edging = build("edges", WHOLE, () => EDGES);

  /** Waits for a program and gives the places of its numbers, or nothing when it could not be built. */
  const placesOf = (made: Program) => {
    if (made.at || made.failed) return made.at;
    const { program } = made;
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      console.error("Ultron's face:", made.shaders.map((shader) => gl.getShaderInfoLog(shader)).join("\n"), gl.getProgramInfoLog(program));
      made.failed = true;
      return undefined;
    }
    const count = gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS) as number;
    const names = Array.from({ length: count }, (_, i) => gl.getActiveUniform(program, i)!.name);
    made.at = Object.fromEntries(names.map((name) => [name, locate(program, name)]));
    return made.at;
  };
  type Values = Record<string, number | readonly number[]>;
  const use = (made: Program, pictures: Record<string, number>, values: Values) => {
    const at = placesOf(made);
    if (!at) return false;
    gl.useProgram(made.program);
    for (const [name, unit] of Object.entries(pictures)) if (at[name]) gl.uniform1i(at[name], unit);
    for (const [name, value] of Object.entries(values)) {
      if (!at[name]) continue;
      const list = typeof value === "number" ? [value] : value;
      if (list.length === 1) gl.uniform1fv(at[name], list);
      else if (list.length === 2) gl.uniform2fv(at[name], list);
      else if (list.length === 3) gl.uniform3fv(at[name], list);
      else gl.uniform4fv(at[name], list);
    }
    return true;
  };

  const neededBy = (skin: Skin | undefined): Program[] => {
    const head = skin?.cover?.[0] ?? "plain";
    return [dressing(head), dressing(skin?.suit?.[0] ?? head), eyeing(skin?.eyes?.[0] ?? "glow"), piecing, copying, edging];
  };

  const frameBuffer = gl.createFramebuffer();
  const textures = PICTURES.map(() => gl.createTexture());
  let size = [0, 0];
  const fit = (width: number, height: number) => {
    if (size[0] === width && size[1] === height) return;
    size = [width, height];
    gl.bindFramebuffer(gl.FRAMEBUFFER, frameBuffer);
    textures.forEach((texture, i) => {
      gl.activeTexture(gl.TEXTURE1 + i);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, several.COLOR_ATTACHMENT0_WEBGL + i, gl.TEXTURE_2D, texture, 0);
    });
    several.drawBuffersWEBGL(textures.map((_, i) => several.COLOR_ATTACHMENT0_WEBGL + i));
    gl.activeTexture(gl.TEXTURE0 + OUTLINE_UNIT);
  };

  const corners = new Float32Array(MOST * 6 * CORNER);
  const cornerBuffer = gl.createBuffer();
  const visiBuffer = gl.getParameter(gl.ARRAY_BUFFER_BINDING) as WebGLBuffer | null;
  gl.bindBuffer(gl.ARRAY_BUFFER, cornerBuffer);
  gl.bufferData(gl.ARRAY_BUFFER, corners.byteLength, gl.DYNAMIC_DRAW);
  [2, 4, 4, 4, 4].forEach((count, i) => {
    gl.enableVertexAttribArray(i + 1);
    gl.vertexAttribPointer(i + 1, count, gl.FLOAT, false, CORNER * 4, (i ? 4 * i - 2 : 0) * 4);
  });
  gl.bindBuffer(gl.ARRAY_BUFFER, visiBuffer);

  // How far things that hang loose are behind the head.
  const drag = { x: 0, turn: 0, roll: 0 };

  /** Finds where each piece is now. Gives how many of them each layer has: they lie in the buffer in that order. */
  const place = ({ skin, amount, grown, figure, seen, turn, carried, moved, back, things, hands, clock, loud, dt }: Frame) => {
    const { wide, half, depth, pivot, top } = figure;
    const headSize = Math.sqrt(wide * half);
    const [headX, headY] = [seen.uSway[0]! + seen.uReach[0]!, seen.uReach[1]!];
    const follow = 1 - Math.exp(-dt * 7);
    const across = headX + 0.6 * moved;
    drag.x += (across - drag.x) * follow;
    drag.turn += (turn[0] - drag.turn) * follow;
    drag.roll += (turn[2] - drag.roll) * follow;
    const swing = 4 * (across - drag.x) + 0.7 * (turn[0] - drag.turn) + 0.9 * (turn[2] - drag.roll);
    const landing = turnedBy(turn);
    const layers: number[][][] = LAYERS.map(() => []);
    let room = MOST;
    // A skin's pieces go by the size of the head, and things have sizes of their own.
    const lay = (piece: Piece, grown: number, unit: number) => {
      if (!room) return;
      const spot: Spot = { x: piece.x, y: piece.y, z: piece.z, w: piece.w, h: piece.h, k: piece.k, turn: piece.turn, solid: piece.solid, layer: piece.layer };
      piece.move?.(spot, { t: clock, loud, side: piece.side });
      const scale = grown * unit;
      const [w, h] = [Math.abs(spot.w) * scale, Math.abs(spot.h) * scale];
      if (w < 2e-4 || h < 2e-4 || spot.solid <= 0.01) return;
      // From behind there is no face.
      if (back && (LAYERS[spot.layer] === "face" || (piece.on === "head" && LAYERS[spot.layer] === "front" && Math.hypot(spot.x, spot.y) < 0.9))) return;
      let [x, y, angle] = [0, 0, spot.turn + swing * piece.loose];
      if (piece.on === "head") {
        const [atX, atY] = [spot.x * wide, spot.y * half];
        // On the face it lies on the head's surface.
        const z = Number.isNaN(spot.z) ? depth * Math.sqrt(Math.max(0, headWidthAt(figure, clamp(atY, -half, half)) ** 2 - atX ** 2)) : spot.z * wide;
        const [landedX, landedY] = landing(atX * seen.uWide[0]!, (atY - pivot) * seen.uTall[0]!, z);
        // Things above the head swing from it.
        x = headX + landedX - swing * piece.loose * Math.max(0, atY - half);
        y = headY + landedY + pivot;
        angle -= turn[2];
      } else if (piece.on === "body") {
        x = spot.x * unit + 0.8 * seen.uSway[0]!;
        y = top + spot.y * unit - 0.6 * seen.uSag[0]!;
      } else if (piece.on === "air") {
        x = spot.x * unit + 0.4 * headX;
        y = spot.y * unit + 0.4 * headY;
      } else if (piece.on === "space") [x, y] = [spot.x * unit, spot.y * unit];
      else {
        const [handX, handY, leans] = hands[piece.on];
        const lean = piece.upright ? 0 : piece.on === "left" ? -leans : leans;
        const [offX, offY] = [spot.x * scale, spot.y * scale];
        x = handX + Math.cos(lean) * offX - Math.sin(lean) * offY;
        y = handY + Math.sin(lean) * offX + Math.cos(lean) * offY;
        angle += lean;
      }
      const [c, s] = [Math.cos(angle), Math.sin(angle)];
      const [reachX, reachY] = reachOf(piece.shape, w, h, spot.k).map((reach) => reach + 0.045) as [number, number];
      const what = [c, s, w, h, piece.shape, spot.k, ...piece.tone, Math.min(1, spot.solid), ...piece.deep, spot.layer * 10 + piece.finish];
      const around = [[-1, -1], [1, -1], [1, 1], [-1, -1], [1, 1], [-1, 1]].flatMap(([a, b]) => {
        const [u, v] = [a! * reachX, b! * reachY];
        const [atX, atY] = [x + c * u - s * v, y + s * u + c * v];
        const [alongX, alongY] = carried;
        const spotted = piece.on === "space" ? [atX, atY] : [alongX[0] * atX + alongX[1] * atY + alongX[2], alongY[0] * atX + alongY[1] * atY + alongY[2]];
        return [...spotted, u, v, ...what];
      });
      layers[spot.layer]!.push(around);
      room--;
    };
    const worn: readonly Piece[] = amount > 0 ? (skin?.wears ?? []) : [];
    worn.forEach((piece, i) => lay(piece, grown(i / worn.length), headSize));
    things.forEach((thing) => lay(thing.piece, thing.grown, 1));
    let at = 0;
    const counts = layers.map((layer) => {
      for (const around of layer) {
        corners.set(around, at);
        at += around.length;
      }
      return layer.length;
    });
    if (at) {
      gl.bindBuffer(gl.ARRAY_BUFFER, cornerBuffer);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, corners.subarray(0, at));
      gl.bindBuffer(gl.ARRAY_BUFFER, visiBuffer);
    }
    return counts;
  };

  return {
    /** Starts to build what a skin is drawn with. */
    prepare: (skin: Skin | undefined) => void neededBy(skin),
    /** Whether that is done. */
    isReady: (skin: Skin | undefined) =>
      neededBy(skin).every((made) => made.at || made.failed || !beside || (gl.getProgramParameter(made.program, beside.COMPLETION_STATUS_KHR) as boolean)),
    /** Whether all of it could be built. Waits for it. */
    works: (skin: Skin | undefined) => neededBy(skin).every((made) => placesOf(made)),

    /** Before visi draws the figure: it goes into the pictures. */
    begin(width: number, height: number) {
      fit(width, height);
      gl.bindFramebuffer(gl.FRAMEBUFFER, frameBuffer);
      gl.clear(gl.COLOR_BUFFER_BIT);
    },

    /** After it: puts the pictures and the pieces on the canvas. */
    finish(frame: Frame, whole: () => void) {
      const { skin, amount, figure, seen, look, open, swell, clock, back, edges } = frame;
      const [width, height] = size as [number, number];
      const zoom = seen.uZoom[0]!;
      const grain = 1 / (seen.uUnit[0]! * zoom);
      const counts = place(frame);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      const always = { uRes: [width, height], uClock: clock };

      // From the figure's units to the picture: visi zooms about the neck.
      const root = seen.uBody[0]! - 0.13;
      const [perX, perY] = [(2 * zoom * seen.uUnit[0]!) / width, (2 * zoom * seen.uUnit[0]!) / height];
      const lift = root / zoom - root + seen.uLift[0]! / zoom;
      const across = [perX, 0, 0];
      const up = [0, perY, perY * lift];
      const drawPieces = (layer: Layer) => {
        const which = LAYERS.indexOf(layer);
        if (!counts[which]) return;
        const pictures = { uHeadLayer: unitOf("head"), uBodyLayer: unitOf("body") };
        if (!use(piecing, pictures, { ...always, uAcross: across, uUp: up, uGrain: grain })) return;
        const before = counts.slice(0, which).reduce((sum, count) => sum + count, 0);
        gl.drawArrays(gl.TRIANGLES, before * 6, counts[which]! * 6);
      };
      const copy = (picture: Picture) => {
        if (use(copying, { uLayer: unitOf(picture) }, always)) whole();
      };
      const [shade, shine, tight, rim, rimTone] = skin?.light ?? [0, 0, 10, 0];
      const dress = (part: "head" | "body") => {
        const [kind, scale, a, b, speed] = (part === "body" ? (skin?.suit ?? skin?.cover) : skin?.cover) ?? (["plain", 1, "#000000", "#000000", 0] satisfies Cover);
        const solid = skin?.solid?.[part === "head" ? 0 : 1] ?? 1;
        const pictures = { uLayer: unitOf(part), uPlaces: unitOf(part === "head" ? "headPlaces" : "bodyPlaces"), uFacing: unitOf("facing"), uOutline: OUTLINE_UNIT };
        const ready = use(dressing(kind), pictures, {
          ...always,
          uPart: part === "head" ? 0 : 1,
          uHead: seen.uHead,
          uStretch: [seen.uWide[0]!, seen.uTall[0]!],
          uRange: seen.uRange[0]!,
          uCover: [scale, amount, speed ?? 1],
          uCoverA: rgb(a),
          uCoverB: rgb(b),
          uShade: [shade * amount, shine * amount, tight, rim * amount],
          uRimTone: rgb(rimTone ?? "#ffffff"),
          uSolid: mix(1, solid, amount),
          uGrain: grain / 0.12,
        });
        if (ready) whole();
      };

      drawPieces("back");
      dress("body");
      copy("armsBehind");
      drawPieces("behind");
      dress("head");
      drawPieces("face");
      const [kind, eyeA, eyeB, spots] = skin?.eyes ?? ["glow", "#ffffff"];
      const eyeY = figure.pivot + (seen.uEye[1]! - figure.pivot) * seen.uTall[0]!;
      const eyeX = seen.uEye[0]! * seen.uWide[0]!;
      const looks = [seen.uGaze[0]! + look[0], seen.uGaze[1]! + look[1]] as const;
      const eyes = !back && use(eyeing(kind), { uLayer: unitOf("head"), uPlaces: unitOf("headPlaces"), uFacing: unitOf("facing") }, {
        ...always,
        uEye: seen.uEye,
        uPill: seen.uPill,
        uEyeSize: seen.uEyeSize,
        uEyeForm: seen.uEyeForm,
        uLids: seen.uLids,
        uEyesAt: [looks[0] - eyeX, looks[1] + eyeY, looks[0] + eyeX, looks[1] + eyeY],
        uLookAt: looks,
        uOpened: [seen.uOpen[0]! * open[0], seen.uOpen[1]! * open[1]],
        uSwell: swell,
        uGlow: seen.uGlow,
        uShines: spots?.glow ?? (kind === "glow" ? 1 : 0),
        uEyeA: rgb(eyeA),
        uEyeB: rgb(eyeB ?? "#ffffff"),
        uGrain: grain,
      });
      if (eyes) whole();
      drawPieces("front");
      copy("armsBefore");
      drawPieces("over");
      if (edges > 0.01 && use(edging, {}, { ...always, uAmount: edges })) {
        gl.blendFunc(gl.ZERO, gl.SRC_ALPHA);
        whole();
      }
      gl.disable(gl.BLEND);
    },

    destroy() {
      for (const { program, shaders } of programs.values()) {
        gl.deleteProgram(program);
        shaders.forEach((shader) => gl.deleteShader(shader));
      }
      textures.forEach((texture) => gl.deleteTexture(texture));
      gl.deleteFramebuffer(frameBuffer);
      gl.deleteBuffer(cornerBuffer);
    },
  };
}
export type Painter = ReturnType<typeof createPainter>;
