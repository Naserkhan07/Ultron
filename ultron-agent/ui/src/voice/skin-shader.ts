// The drawing of Ultron's skins, in WebGL shaders. visi draws the bare figure
// into a few pictures: the body, the head, where on them each pixel is, and the
// arms. skin-painter.ts then dresses the body and the head in a surface, gives
// them eyes, and draws the pieces round them, such as ears, hats and snow.
// Each surface and each kind of eye is a small shader of its own, so a graphics
// card has the next one ready long before it is needed.

/** The shapes a piece can have. Each gives the distance of `q` to a shape of half size `b`; `k` is a number each reads in its own way. */
const SHAPE_CODE = {
  oval: "return ovalDistance(q, b);",
  box: "return roundBox(q, b, k * least);",
  cone: /* glsl */ `
      // k is how wide its top is.
      float r = 0.16 * least;
      vec2 low = vec2(b.x - r, b.y - r);
      float high = max(k * b.x - r, 0.0);
      q.x = abs(q.x);
      vec2 to = vec2(high, low.y), way = vec2(high - low.x, 2.0 * low.y);
      vec2 ca = vec2(q.x - min(q.x, q.y < 0.0 ? low.x : high), abs(q.y) - low.y);
      vec2 cb = q - to + way * clamp(dot(to - q, way) / dot(way, way), 0.0, 1.0);
      float inside = cb.x < 0.0 && ca.y < 0.0 ? -1.0 : 1.0;
      return inside * sqrt(min(dot(ca, ca), dot(cb, cb))) - r;`,
  horn: /* glsl */ `
      // It stands on its lower end and k bends its upper end to the right.
      float along = clamp((q.y + b.y) / (2.0 * b.y), 0.0, 1.0);
      float wide = b.x * (1.0 - 0.9 * along);
      float d = (abs(q.x - k * b.y * along * along) - wide) / sqrt(1.0 + k * k * along * along);
      float past = abs(q.y) - b.y;
      if (past <= 0.0) return d;
      return length(vec2(max(d + 0.8 * wide, 0.0), past)) - 0.8 * wide;`,
  tube: /* glsl */ `
      // It stands on its lower end and k bends its upper end to the right.
      float along = clamp((q.y + b.y) / (2.0 * b.y), 0.0, 1.0);
      float wide = b.x;
      float d = (abs(q.x - k * b.y * along * along) - wide) / sqrt(1.0 + k * k * along * along);
      float past = abs(q.y) - b.y;
      if (past <= 0.0) return d;
      return length(vec2(max(d + 0.8 * wide, 0.0), past)) - 0.8 * wide;`,
  ring: "return abs(ovalDistance(q, b)) - k * least;",
  star: /* glsl */ `
      const vec2 ONE = vec2(0.8090170, -0.5877853);
      const vec2 TWO = vec2(-0.8090170, -0.5877853);
      q.x = abs(q.x);
      q -= 2.0 * max(dot(ONE, q), 0.0) * ONE;
      q -= 2.0 * max(dot(TWO, q), 0.0) * TWO;
      q.x = abs(q.x);
      q.y -= b.x;
      vec2 ba = k * vec2(-ONE.y, ONE.x) - vec2(0.0, 1.0);
      float h = clamp(dot(q, ba) / dot(ba, ba), 0.0, b.x);
      return length(q - ba * h) * sign(q.y * ba.x - q.x * ba.y) - 0.08 * b.x;`,
  heart: /* glsl */ `
      vec2 h = vec2(abs(q.x), q.y) / (1.66 * b) + vec2(0.0, 0.56);
      float d = h.y + h.x > 1.0
        ? sqrt(dot(h - vec2(0.25, 0.75), h - vec2(0.25, 0.75))) - 0.3535534
        : sqrt(min(dot(h - vec2(0.0, 1.0), h - vec2(0.0, 1.0)), dot(h - 0.5 * max(h.x + h.y, 0.0), h - 0.5 * max(h.x + h.y, 0.0)))) * sign(h.x - h.y);
      return d * 1.66 * least;`,
  curve: /* glsl */ `
      // A line that bends up at both ends, like a smile. k below 0 bends it down.
      float u = clamp(q.x / b.x, -1.0, 1.0);
      float d = (abs(q.y - k * b.x * (u * u - 0.5)) - b.y * (1.0 - 0.45 * u * u)) / sqrt(1.0 + 4.0 * k * k * u * u);
      float past = abs(q.x) - b.x;
      return past > 0.0 ? length(vec2(past, max(d, 0.0))) : d;`,
  leaf: /* glsl */ `
      float u = clamp(q.y / b.y, -1.0, 1.0);
      float slope = 2.0 * b.x * u / b.y;
      float d = (abs(q.x - k * b.x * u * u) - b.x * (1.0 - u * u)) / sqrt(1.0 + slope * slope);
      float past = abs(q.y) - b.y;
      return past > 0.0 ? length(vec2(max(d, 0.0), past)) : d;`,
  drop: /* glsl */ `
      // Round below and pointed above. k makes it flicker.
      float along = clamp((q.y + b.y) / (2.0 * b.y), 0.0, 1.0);
      q.x -= k * b.x * along * sin(uClock * 8.0 + 4.0 * along + 60.0 * b.x);
      float d = (abs(q.x) - 2.6 * b.x * sqrt(along) * (1.0 - along)) * 0.72;
      float past = abs(q.y) - b.y;
      return past > 0.0 ? length(vec2(max(d, 0.0), past)) : d;`,
  bolt: /* glsl */ `
      float along = clamp((q.y + b.y) / (2.0 * b.y), 0.0, 1.0);
      float zig = abs(fract(along * 1.5 + 0.25) - 0.5) * 4.0 - 1.0;
      float d = (abs(q.x - 0.5 * b.x * zig - 0.35 * b.x * (along - 0.5)) - 0.55 * b.x * (0.12 + along)) * 0.6;
      float past = abs(q.y) - b.y;
      return past > 0.0 ? length(vec2(max(d, 0.0), past)) : d;`,
  flower: /* glsl */ `
      // k petals, or the teeth of a wheel when k has a half.
      float n = floor(k), a = atan(q.y / b.y, q.x / b.x);
      float rim = k - n > 0.25 ? 0.84 + 0.16 * smoothstep(-0.3, 0.3, cos(n * a)) : 0.8 + 0.2 * abs(cos(0.5 * n * a));
      return (length(q / b) - rim) * least * 0.85;`,
  crown: /* glsl */ `
      float u = q.x / (b.x * (1.0 + 0.14 * q.y / b.y));
      float tooth = 1.0 - 2.0 * abs(fract((0.5 * u + 0.5) * k) - 0.5);
      float d = max((abs(u) - 1.0) * b.x, (q.y - b.y * (2.0 * tooth - 1.0) * 0.9 - 0.1 * b.y) * 0.55);
      return max(min(d, max((abs(u) - 1.0) * b.x, q.y + 0.25 * b.y)), -q.y - b.y);`,
  dome: /* glsl */ `
      // Flat below, or hollow with k.
      float d = ovalDistance(q + vec2(0.0, b.y), vec2(b.x, 2.0 * b.y));
      float u = q.x / b.x;
      return smax(d, -(q.y + b.y) + k * b.y * (1.0 - u * u), 0.18 * least);`,
  moon: "return max(length(q) - b.x, 0.82 * b.x - length(q - vec2(k * b.x, 0.12 * b.x)));",
  gem: /* glsl */ `
      // k sides, standing on a corner.
      float part = 6.2831853 / k;
      float a = atan(q.x / b.x, q.y / b.y) + 0.5 * part;
      return (cos(floor(0.5 + a / part) * part - a) * length(q / b) - cos(0.5 * part)) * least;`,
  sparkle: /* glsl */ `
      vec2 u = abs(q) / b;
      return max((sqrt(u.x) + sqrt(u.y) - 1.0) * 0.55, length(u) - 1.0) * least;`,
  note: /* glsl */ `
      float d = ovalDistance(q - vec2(-0.35 * b.x, -0.7 * b.y), vec2(0.55 * b.x, 0.3 * b.y));
      d = min(d, roundBox(q - vec2(0.1 * b.x, 0.12 * b.y), vec2(0.1 * b.x, 0.85 * b.y), 0.0));
      vec2 f = q - vec2(0.1 * b.x, 0.95 * b.y);
      return min(d, max((abs(f.y + 0.75 * max(f.x, 0.0)) - 0.2 * b.y) * 0.8, max(-f.x, f.x - 0.8 * b.x)));`,
  flake: /* glsl */ `
      float a = mod(atan(q.y, q.x), 1.0471976) - 0.5235988;
      float r = length(q);
      vec2 u = r * vec2(cos(a), abs(sin(a)));
      float thick = 0.09 * b.x;
      float d = max(u.y - thick, u.x - b.x);
      vec2 v = u - vec2(0.55 * b.x, 0.0);
      return min(d, max(abs(v.x - v.y) * 0.7071 - 0.8 * thick, max(-v.y, v.y - 0.28 * b.x)));`,
  butterfly: /* glsl */ `
      q.x = abs(q.x);
      float d = ovalDistance(mat2(0.82, 0.57, -0.57, 0.82) * (q - vec2(0.52 * b.x, 0.38 * b.y)), vec2(0.55 * b.x, 0.42 * b.y));
      return min(d, ovalDistance(mat2(0.82, -0.57, 0.57, 0.82) * (q - vec2(0.42 * b.x, -0.45 * b.y)), vec2(0.4 * b.x, 0.34 * b.y)));`,
  cloud: /* glsl */ `
      vec2 u = q / b;
      float d = min(length(u - vec2(-0.52, -0.28)) - 0.46, min(length(u - vec2(-0.08, 0.18)) - 0.7, length(u - vec2(0.55, -0.22)) - 0.45));
      return max(smin(d, max(abs(u.x) - 0.6, abs(u.y + 0.5) - 0.22), 0.12), -u.y - 0.74) * least;`,
  cross: /* glsl */ `
      // A cross with arms k wide.
      vec2 u = abs(q);
      return min(max(u.x - b.x, u.y - k * b.y), max(u.y - b.y, u.x - k * b.x));`,
  arc: /* glsl */ `
      // Part of a ring: its radius, half its thickness, and how far it runs to each side of its top, in radians.
      vec2 u = vec2(abs(q.x), q.y), end = vec2(sin(k), cos(k));
      return (end.y * u.x > end.x * u.y ? length(u - b.x * end) : abs(length(u) - b.x)) - b.y;`,
  wave: /* glsl */ `
      // A string that swings: k half waves in it.
      float along = clamp(q.x / b.x, -1.0, 1.0);
      float high = b.y * (1.0 - along * along), at_ = 1.5708 * k * along - 7.0 * uClock;
      float slope = high * 1.5708 * k / b.x * cos(at_);
      return length(vec2(max(abs(q.x) - b.x, 0.0), (q.y - high * sin(at_)) / sqrt(1.0 + slope * slope))) - 0.007;`,
  check: "return min(line(q, b * vec2(-0.8, -0.05), b * vec2(-0.25, -0.65)), line(q, b * vec2(-0.25, -0.65), b * vec2(0.8, 0.7))) - 0.2 * least;",
  ask: /* glsl */ `
      // A question mark.
      vec2 u = q - vec2(0.0, 0.42 * b.y);
      u = vec2(0.3907 * u.x - 0.9205 * u.y, 0.9205 * u.x + 0.3907 * u.y);
      u.x = abs(u.x);
      float r = 0.42 * b.y;
      float d = -0.3907 * u.x > 0.9205 * u.y ? length(u - r * vec2(0.9205, -0.3907)) : abs(length(u) - r);
      d = min(d, line(q, vec2(0.0), vec2(0.0, -0.32 * b.y)));
      return min(d - 0.14 * b.y, length(q - vec2(0.0, -0.8 * b.y)) - 0.17 * b.y);`,
  zed: /* glsl */ `
      vec2 far = 0.72 * b;
      return min(line(q, vec2(-far.x, far.y), far), min(line(q, far, -far), line(q, -far, vec2(far.x, -far.y)))) - 0.2 * least;`,
} as const;
export type Shape = keyof typeof SHAPE_CODE;
export const SHAPES = Object.keys(SHAPE_CODE) as Shape[];

/** How a piece is coloured with its two colours. */
export const FINISHES = ["soft", "inner", "glow", "metal", "glass", "stripes", "flat", "aura"] as const;
export type Finish = (typeof FINISHES)[number];

/** Where a piece is drawn: behind all, between body and head, before the head, painted on the head under the eyes, or before the hands. */
export const LAYERS = ["back", "behind", "front", "face", "over"] as const;
export type Layer = (typeof LAYERS)[number];

// The surfaces. Each changes the colour `c` at a place, and may set `own`, how
// much it shines by itself. `at` is the place in space and `uv` the place
// round the head, `n` the way it faces, `s` how fine it is, `t` the time, and
// `A` and `B` its two colours.

/** These also have two layers of clouds, `f` and `g`. */
const CLOUDED = {
  galaxy: /* glsl */ `
      c = mix(c, A, smoothstep(0.42, 0.72, f));
      c = mix(c, B, 0.85 * smoothstep(0.5, 0.75, g));
      c += 0.5 * B * smoothstep(0.66, 0.85, f);
      vec4 star = scattered(uv * 5.0, 0.7);
      float lit = smoothstep(0.13 * star.z, 0.0, length(star.xy)) * (0.45 + 0.55 * sin(uClock * (1.5 + 3.0 * star.w) + 40.0 * star.z));
      star = scattered(uv * 9.0 + 3.7, 0.7);
      lit += 0.7 * smoothstep(0.12 * star.w, 0.0, length(star.xy));
      c += lit;
      own = 0.75;`,
  marble: /* glsl */ `
      float vein = abs(f - 0.5 + 0.12 * sin(3.0 * at.x + 2.0 * at.y));
      c = mix(c, A, 0.55 * smoothstep(0.12, 0.0, vein) + 0.25 * smoothstep(0.4, 0.7, g));
      c = mix(c, B, smoothstep(0.022, 0.008, vein));`,
  clouds: /* glsl */ `
      c = mix(c, B, 0.6 * smoothstep(0.42, 0.55, f));
      c = mix(c, A, smoothstep(0.48, 0.62, f));
      c *= 0.9 + 0.2 * smoothstep(0.45, 0.75, g);`,
  smoke: /* glsl */ `
      c = mix(c, A, smoothstep(0.36, 0.66, g));
      c = mix(c, B, smoothstep(0.5, 0.74, f) * smoothstep(0.4, 0.6, g));`,
  camo: /* glsl */ `
      c = mix(c, A, smoothstep(0.5, 0.52, f));
      c = mix(c, B, smoothstep(0.52, 0.54, g));`,
  contour: /* glsl */ `
      float line = abs(fract(f * 11.0) - 0.5) * 2.0;
      float low = floor(f * 11.0) / 11.0;
      c = mix(c, A, smoothstep(0.35, 0.7, low));
      c = mix(c, B, smoothstep(0.78, 0.95, line));`,
  wood: /* glsl */ `
      float ring = 0.5 + 0.5 * sin(26.0 * f + 2.0 * at.x);
      c = mix(c, A, 0.75 * smoothstep(0.35, 0.95, ring));
      c = mix(c, B, 0.55 * smoothstep(0.55, 0.8, noise3(vec3(at.x * 16.0, at.y * 1.6, at.z * 16.0))));`,
  tiger: /* glsl */ `
      // Thin at the middle of the face and thick at the sides.
      float side = smoothstep(0.15, 1.0, abs(uv.x));
      float wave = sin(uv.y * 7.0 * s + 5.0 * f + 1.6 * abs(uv.x));
      c = mix(c, A, smoothstep(1.02 - 0.75 * side, 1.12 - 0.75 * side, wave) * step(-3.0, uv.y));
      c = mix(c, B, 0.7 * smoothstep(0.2, -0.75, at.y) * (1.0 - side) * step(-1.4, at.y));`,
  zebra: /* glsl */ `
      float wave = sin(uv.y * 8.0 * s + 7.0 * f - 2.2 * abs(uv.x));
      c = mix(c, A, smoothstep(-0.02, 0.12, wave));`,
  flames: /* glsl */ `
      float heat = f + 0.35 * g - 0.42 * smoothstep(-1.2, 1.4, at.y);
      c = mix(c, A, smoothstep(0.28, 0.42, heat));
      c = mix(c, B, smoothstep(0.42, 0.56, heat));
      c = mix(c, vec3(1.0, 0.98, 0.85), 0.8 * smoothstep(0.6, 0.72, heat));
      own = 0.85;`,
  aurora: /* glsl */ `
      float band = sin(2.6 * uv.x + 6.0 * f + 0.5 * t);
      float curtain = pow(0.5 + 0.5 * band, 3.0) * (0.55 + 0.45 * sin(24.0 * uv.x + 10.0 * f));
      c = mix(c, mix(A, B, smoothstep(-0.6, 0.9, at.y + 0.6 * (g - 0.5))), clamp(1.3 * curtain, 0.0, 1.0));
      vec4 star = scattered(uv * 6.0, 0.7);
      c += 0.8 * smoothstep(0.08 * star.z, 0.0, length(star.xy));
      own = 0.8;`,
  frost: /* glsl */ `
      float ridge = 1.0 - abs(2.0 * g - 1.0);
      c = mix(c, A, smoothstep(0.72, 0.96, ridge));
      c = mix(c, B, 0.6 * smoothstep(0.45, 0.75, f));
      vec4 bit = scattered(uv * 8.0, 0.7);
      c += 0.9 * smoothstep(0.1 * bit.z, 0.0, length(bit.xy)) * max(0.0, sin(uClock * 2.0 + 50.0 * bit.w));`,
  holo: /* glsl */ `
      vec3 sheen = rainbow(0.9 * n.y + 0.55 * n.x + 1.1 * f + 0.09 * t);
      c = mix(c, sheen, 0.62);
      c = mix(c, vec3(1.0), 0.45 * smoothstep(0.55, 0.8, sin(9.0 * (n.x + n.y) + 7.0 * f) * 0.5 + 0.5));
      own = 0.35;`,
  electric: /* glsl */ `
      float arc = 0.016 / (abs(f - 0.5) + 0.008) + 0.012 / (abs(g - 0.47) + 0.008);
      arc *= 0.55 + 0.45 * sin(uClock * 9.0 + 14.0 * noise3(at * 1.4 + uClock));
      c = mix(c, A, clamp(arc, 0.0, 1.0));
      c = mix(c, B, clamp(arc - 0.9, 0.0, 1.0));
      own = 0.8;`,
  melon: /* glsl */ `
      float wave = sin(uv.x * 6.0 * s + 3.4 * (f - 0.5) + 0.8 * sin(9.0 * uv.y + 6.0 * g));
      c = mix(c, A, smoothstep(0.1, 0.35, wave));
      c = mix(c, B, 0.35 * smoothstep(0.5, 0.8, g));`,
  earth: /* glsl */ `
      float land = smoothstep(0.5, 0.53, f);
      c = mix(c, mix(A, B, smoothstep(0.55, 0.68, f)), land);
      float cap = smoothstep(0.95, 1.1, abs(at.y) + 0.35 * g);
      c = mix(c, vec3(0.96), cap);
      c = mix(c, vec3(1.0), 0.75 * smoothstep(0.52, 0.66, cloudy(at * 1.5 * s + vec3(0.4 * t, 5.0, 0.0))));`,
  water: /* glsl */ `
      // Light on water.
      vec2 w = uv * 2.4 * s + 0.6 * f;
      float bright = 0.0;
      for (int i = 0; i < 3; i++) {
        float m = float(i);
        w += 0.55 * vec2(sin(1.7 * w.y + t + m), cos(1.5 * w.x - 0.8 * t + 2.0 * m));
        bright += 0.05 / (0.04 + abs(sin(w.x + m) * cos(w.y)));
      }
      c = mix(c, A, clamp(0.5 * bright - 0.12, 0.0, 0.85));
      c = mix(c, B, smoothstep(1.3, 3.2, bright));
      own = 0.35;`,
} as const;

/** These also have the nearest cell: how far its middle is, how far its edge is, and two numbers of its own. */
const CELLED = {
  lava: /* glsl */ `
      float heat = 0.65 + 0.35 * sin(t * 1.6 + 6.0 * cell.z + 2.0 * at.y);
      float crack = smoothstep(0.17, 0.02, cell.y);
      c = c * (0.7 + 0.5 * cell.z);
      c = mix(c, A, crack * (0.65 + 0.35 * heat));
      c = mix(c, B, smoothstep(0.075, 0.0, cell.y) * heat);
      c += 0.3 * A * smoothstep(0.42, 0.0, cell.y) * heat;
      own = crack;`,
  rosette: /* glsl */ `
      float spot = cell.x + 0.12 * (noise3(at * 7.0) - 0.5);
      c = mix(c, B, smoothstep(0.42, 0.38, spot));
      c = mix(c, A, smoothstep(0.42, 0.38, spot) * smoothstep(0.2, 0.25, spot) * smoothstep(0.1, 0.35, noise3(at * 4.0 + 5.0)));`,
  patches: /* glsl */ `
      float edge = cell.y + 0.08 * (noise3(at * 6.0) - 0.5);
      c = mix(c, mix(A, B, cell.w), smoothstep(0.1, 0.16, edge) * step(cell.z, 0.94));`,
  crystal: /* glsl */ `
      vec3 face = normalize(vec3(cell.z - 0.5, cell.w - 0.5, 0.55) + 0.5 * n);
      float light = max(dot(face, normalize(LAMP)), 0.0);
      c = mix(c * 0.55, mix(c, A, 0.5), light);
      c = mix(c, B, pow(max(dot(face, normalize(vec3(sin(0.5 * uClock), 0.6, 1.0))), 0.0), 18.0));
      c = mix(c, B, 0.55 * smoothstep(0.05, 0.0, cell.y));`,
  terrazzo: /* glsl */ `
      float chip = smoothstep(0.16, 0.2, cell.y) * step(0.4, cell.z);
      c = mix(c, cell.w < 0.33 ? A : cell.w < 0.66 ? B : mix(A, B, 0.5) * 0.7, chip);`,
  stained: /* glsl */ `
      vec3 pane = mix(mix(A, B, cell.w), rainbow(cell.z), 0.55);
      c = pane * (0.75 + 0.5 * cell.x);
      own = 0.4;
      float lead = smoothstep(0.11, 0.07, cell.y);
      c = mix(c, vec3(0.05, 0.05, 0.08), lead);
      own *= 1.0 - lead;`,
  splash: /* glsl */ `
      float blob = cell.x + 0.3 * (noise3(at * 5.0) - 0.5);
      c = mix(c, mix(rainbow(cell.z), cell.w < 0.5 ? A : B, 0.45), smoothstep(0.46, 0.43, blob));`,
  stone: /* glsl */ `
      c *= 0.72 + 0.5 * cell.z;
      c = mix(c, B, 0.35 * smoothstep(0.35, 0.7, noise3(at * 9.0)));
      c = mix(c, A, smoothstep(0.12, 0.04, cell.y));`,
} as const;

const DRAWN = {
  plain: "",
  scales: /* glsl */ `
      vec2 g = uv * s * vec2(3.4, 4.6);
      float row = floor(g.y);
      vec2 a = vec2(fract(g.x + 0.5 * mod(row, 2.0)) - 0.5, 1.0 - fract(g.y));
      float r = length(a * vec2(1.75, 0.86));
      if (r > 0.9) {
        // Between two of them the row below shows.
        a = vec2(fract(g.x + 0.5 * mod(row, 2.0) + 0.5) - 0.5, fract(g.y));
        row -= 1.0;
        r = length(a * vec2(1.75, 0.86));
      }
      float glint = 0.5 + 0.5 * sin(1.3 * uClock + 0.8 * row + 2.0 * uv.x);
      c *= mix(1.15, 0.72, smoothstep(0.25, 0.9, r));
      c = mix(c, B, (0.3 + 0.3 * glint) * smoothstep(0.55, 0.0, r));
      c = mix(c, A, smoothstep(0.76, 0.88, r));`,
  feathers: /* glsl */ `
      vec2 g = uv * s * vec2(3.0, 2.9);
      float row = floor(g.y);
      vec2 a = vec2(fract(g.x + 0.5 * mod(row, 2.0)) - 0.5, 1.0 - fract(g.y));
      float r = length(a * vec2(1.75, 0.86));
      if (r > 0.9) {
        // Between two of them the row below shows.
        a = vec2(fract(g.x + 0.5 * mod(row, 2.0) + 0.5) - 0.5, fract(g.y));
        row -= 1.0;
        r = length(a * vec2(1.75, 0.86));
      }
      float glint = 0.5 + 0.5 * sin(1.3 * uClock + 0.8 * row + 2.0 * uv.x);
      c *= mix(1.15, 0.72, smoothstep(0.25, 0.9, r));
      c = mix(c, B, (0.3 + 0.3 * glint) * smoothstep(0.55, 0.0, r));
      c = mix(c, A, smoothstep(0.76, 0.88, r));
      c = mix(c, A, 0.6 * smoothstep(0.05, 0.02, abs(a.x)));`,
  honeycomb: /* glsl */ `
      vec2 g = uv * s * 2.5;
      const vec2 SIDE = vec2(1.0, 1.7320508);
      vec2 a = mod(g, SIDE) - 0.5 * SIDE, b = mod(g - 0.5 * SIDE, SIDE) - 0.5 * SIDE;
      vec2 q = dot(a, a) < dot(b, b) ? a : b;
      float who = hash2(floor((g - q) * 2.0 + 0.5) + 31.0);
      float edge = 0.5 - max(dot(abs(q), vec2(0.5, 0.8660254)), abs(q.x));
      c *= 0.8 + 0.4 * who;
      float lit = smoothstep(0.75, 1.0, sin(t + 6.2832 * who));
      c = mix(c, B, 0.8 * lit);
      c = mix(c, A, smoothstep(0.075, 0.045, edge));
      own = lit;`,
  circuit: /* glsl */ `
      vec2 g = uv * s * 3.6;
      vec2 id = floor(g), q = fract(g) - 0.5;
      float east = step(0.42, hash2(id + vec2(0.5, 0.0))), west = step(0.42, hash2(id - vec2(0.5, 0.0)));
      float north = step(0.5, hash2(id + vec2(7.0, 0.5))), south = step(0.5, hash2(id + vec2(7.0, -0.5)));
      float d = 9.0;
      if (east > 0.5) d = min(d, max(abs(q.y), -q.x));
      if (west > 0.5) d = min(d, max(abs(q.y), q.x));
      if (north > 0.5) d = min(d, max(abs(q.x), -q.y));
      if (south > 0.5) d = min(d, max(abs(q.x), q.y));
      float pad = east + west + north + south < 1.5 ? 0.24 : hash2(id + 3.0) > 0.8 ? 0.2 : 0.0;
      float line = smoothstep(0.085, 0.045, d);
      float pulse = pow(0.5 + 0.5 * sin(2.2 * (g.x + g.y * (hash2(id + 60.0) > 0.5 ? 1.0 : -1.0)) - 3.0 * t), 6.0);
      c = mix(c, A, 0.75 * line);
      c = mix(c, B, line * pulse);
      float disc = length(q);
      c = mix(c, A, smoothstep(pad, pad - 0.05, disc) * step(0.01, pad));
      c = mix(c, plain * 0.5, smoothstep(0.1, 0.07, disc) * step(0.01, pad));
      own = line * pulse;`,
  knit: /* glsl */ `
      vec2 g = uv * s * vec2(5.2, 6.4);
      float across = fract(g.x) - 0.5;
      float up = g.y - 1.25 * abs(across);
      float row = floor(up), col = floor(g.x);
      float in_ = fract(up);
      float band = mod(row, 9.0);
      if (band < 1.5) c = A;
      else if (band > 3.5 && band < 5.5 && mod(col + row, 2.0) < 0.5) c = B;
      else if (band > 6.5 && band < 7.5 && mod(col, 3.0) < 0.5) c = A;
      c *= 0.62 + 0.5 * smoothstep(0.0, 0.35, in_) * smoothstep(1.05, 0.75, in_) - 0.22 * smoothstep(0.34, 0.5, abs(across)) - 0.18 * smoothstep(0.1, 0.0, abs(across));`,
  pixels: /* glsl */ `
      vec2 g = uv * s * 4.5;
      vec2 id = floor(g), q = fract(g);
      float who = hash2(id + 12.0);
      c = mix(c, A, step(0.62, who));
      c = mix(c, B, step(0.86, who));
      c *= 0.94 + 0.12 * step(0.5, hash2(id + 44.0));
      c *= 1.0 + 0.16 * (step(0.88, q.y) + step(q.x, 0.12)) - 0.2 * (step(q.y, 0.12) + step(0.88, q.x));`,
  code: /* glsl */ `
      vec2 g = uv * s * vec2(5.5, 4.6);
      float col = floor(g.x);
      float pace = 0.6 + 1.2 * hash2(vec2(col, 3.0));
      float row = floor(g.y);
      float tail = fract((row + t * 5.0 * pace) / 9.0 + hash2(vec2(col, 9.0)));
      vec2 bit = floor(fract(g) * vec2(5.0, 6.0));
      float mark = step(0.48, hash2(bit + 7.0 * vec2(col, row) + floor(uClock * 2.5 * pace) * 13.0)) * step(0.5, bit.x) * step(0.5, bit.y);
      c = mix(c, A, mark * pow(1.0 - tail, 1.6));
      c = mix(c, B, mark * smoothstep(0.12, 0.0, tail));
      own = 0.85;`,
  wire: /* glsl */ `
      vec2 g = uv * s * 2.6;
      vec2 q = abs(fract(g) - 0.5);
      float d = 0.5 - max(q.x, q.y);
      c = mix(c, A, clamp(smoothstep(0.045, 0.02, d) + 0.35 * exp(-d * 9.0), 0.0, 1.0));
      float scan = smoothstep(0.28, 0.0, abs(at.y - 2.6 * fract(0.25 * t) + 1.3));
      c = mix(c, B, 0.55 * scan * (0.3 + smoothstep(0.1, 0.0, d)));
      own = 0.8;`,
  swirl: /* glsl */ `
      float a = atan(at.y, at.x), r = length(at.xy);
      float wave = sin(3.0 * a + 4.2 * s * r - t);
      c = mix(c, A, smoothstep(-0.12, 0.12, wave));
      c = mix(c, B, smoothstep(0.82, 0.92, wave));`,
  dots: /* glsl */ `
      vec2 g = uv * s * 2.4;
      float row = floor(g.y);
      g.x += 0.5 * mod(row, 2.0);
      float d = length(fract(g) - 0.5);
      c = mix(c, hash2(vec2(floor(g.x), row) + 8.0) > 0.7 ? B : A, smoothstep(0.31, 0.27, d));`,
  diamonds: /* glsl */ `
      vec2 g = uv * s * vec2(1.7, 1.15);
      vec2 q = vec2(g.x + g.y, g.x - g.y);
      c = mix(c, A, step(0.5, mod(floor(q.x) + floor(q.y), 2.0)));
      vec2 e = abs(fract(q) - 0.5);
      c = mix(c, B, smoothstep(0.455, 0.475, max(e.x, e.y)));`,
  plates: /* glsl */ `
      vec2 g = uv * s * vec2(1.35, 1.7);
      g.x += 0.5 * mod(floor(g.y), 2.0);
      vec2 id = floor(g), q = abs(fract(g) - 0.5);
      c *= 0.86 + 0.28 * hash2(id + 15.0);
      c *= 1.0 + 0.12 * (fract(g.y) - 0.5);
      float seam = 0.5 - max(q.x, q.y);
      c = mix(c, A, smoothstep(0.045, 0.02, seam));
      float rivet = length((0.5 - q) - 0.13);
      c = mix(c, B, smoothstep(0.065, 0.045, rivet));`,
  chrome: /* glsl */ `
      // The room it stands in, mirrored: sky, a bright line of horizon and ground.
      float up = n.y + 0.12 * sin(5.0 * n.x + 0.7 * uClock);
      vec3 sky = mix(c, B, smoothstep(0.0, 0.75, up));
      vec3 ground = mix(A, c, smoothstep(-0.9, -0.05, up));
      c = up > 0.0 ? sky : ground;
      c = mix(c, vec3(1.0), 0.75 * smoothstep(0.07, 0.0, abs(up - 0.02)));
      c = mix(c, vec3(1.0), 0.5 * smoothstep(0.16, 0.0, abs(n.x + 0.45 - 0.15 * sin(0.6 * uClock))) * smoothstep(0.0, 0.5, up));`,
  stitches: /* glsl */ `
      c *= 0.88 + 0.24 * noise3(at * 2.2 * s);
      float seams = 9.0;
      vec2 q = vec2(uv.x - 0.55 - 0.12 * sin(4.0 * uv.y), uv.y);
      seams = min(seams, abs(q.x));
      float cross_ = smoothstep(0.05, 0.025, abs(fract(q.y * 3.2) - 0.5) / 3.2 * 2.0) * smoothstep(0.19, 0.15, abs(q.x));
      vec2 w = vec2(uv.y - 0.5 - 0.1 * sin(3.0 * uv.x), uv.x);
      if (uv.x < 0.5) {
        seams = min(seams, abs(w.x));
        cross_ = max(cross_, smoothstep(0.05, 0.025, abs(fract(w.y * 3.2) - 0.5) / 3.2 * 2.0) * smoothstep(0.17, 0.13, abs(w.x)));
      }
      vec2 v = vec2(uv.y + 1.9 + 0.2 * uv.x, uv.x);
      seams = min(seams, abs(v.x));
      cross_ = max(cross_, smoothstep(0.05, 0.025, abs(fract(v.y * 3.2) - 0.5) / 3.2 * 2.0) * smoothstep(0.17, 0.13, abs(v.x)));
      if (q.x > 0.0) c = mix(c, B, 0.55);
      c = mix(c, A, max(cross_, smoothstep(0.045, 0.025, seams)));`,
  bandage: /* glsl */ `
      float row = floor(uv.y * 2.7 * s);
      float tilt = 0.35 * (hash2(vec2(row, 4.0)) - 0.5);
      float g = uv.y * 2.7 * s + tilt * uv.x * 1.6 + 0.08 * sin(3.0 * uv.x + row);
      row = floor(g);
      float q = fract(g);
      c *= 0.84 + 0.26 * hash2(vec2(row, 20.0));
      c *= 0.74 + 0.3 * smoothstep(0.0, 0.3, q);
      c *= 0.96 + 0.08 * step(0.5, fract(uv.x * 22.0));
      c = mix(c, A, smoothstep(0.1 + 0.08 * hash2(vec2(row, 50.0)), 0.02, q));`,
  bricks: /* glsl */ `
      vec2 g = uv * s * vec2(1.7, 3.4);
      g.x += 0.5 * mod(floor(g.y), 2.0);
      vec2 id = floor(g), q = fract(g);
      c = mix(c, B, 0.8 * hash2(id + 6.0));
      c *= 0.92 + 0.16 * noise3(at * 9.0);
      c = mix(c, A, 1.0 - smoothstep(0.03, 0.06, min(q.x, 1.0 - q.x)) * smoothstep(0.06, 0.11, min(q.y, 1.0 - q.y)));`,
  glitch: /* glsl */ `
      float beat_ = floor(uClock * 7.0);
      float row = floor(uv.y * 8.0 * s);
      float who = hash2(vec2(row, beat_));
      float slip = (who - 0.5) * step(0.7, hash2(vec2(row, beat_ + 9.0)));
      float blocks = hash2(vec2(floor((uv.x + slip) * 3.0), row + floor(uClock * 2.0)));
      c = mix(c, A, step(0.8, blocks));
      c = mix(c, B, step(0.93, blocks));
      c = mix(c, vec3(1.0), 0.8 * step(0.95, who) * step(0.4, fract(uv.x * 2.0 + who)));
      c *= 0.86 + 0.14 * step(0.5, fract(uv.y * 14.0));
      own = 0.6;`,
  disco: /* glsl */ `
      vec2 g = uv * s * 5.0;
      vec2 id = floor(g), q = abs(fract(g) - 0.5);
      float who = hash2(id + 2.0);
      float flash = pow(max(0.0, sin(6.2832 * who + 1.7 * uClock + 5.0 * n.x + 3.0 * n.y)), 5.0);
      c = c * (0.35 + 0.75 * who);
      c = mix(c, rainbow(who + 0.12 * uClock), 0.45);
      c = mix(c, vec3(1.0), flash);
      c = mix(c, A, smoothstep(0.43, 0.47, max(q.x, q.y)));
      own = flash;`,
  retro: /* glsl */ `
      // A low sun cut into bars, over a road of light.
      float r = length(vec2(at.x, at.y + 0.1));
      float cut = step(0.0, sin(at.y * 21.0 + 0.6 * t) + 1.7 * (at.y + 0.35));
      c = mix(c, mix(A, B, smoothstep(-0.8, 0.9, at.y)), smoothstep(1.0, 0.97, r) * cut);
      if (at.y < -1.5) {
        vec2 g = vec2(at.x / (0.6 - 0.5 * at.y), 3.0 / (0.6 - at.y) + 0.12 * t);
        vec2 q = abs(fract(g * vec2(4.0, 5.0)) - 0.5);
        c = mix(c, A, smoothstep(0.42, 0.48, max(q.x, q.y)));
      }
      own = 0.6;`,
  split: /* glsl */ `
      float edge = uv.x + 0.13 * (abs(fract(uv.y * 1.6 * s) - 0.5) * 4.0 - 1.0);
      c = mix(c, A, smoothstep(-px, px, edge));
      c = mix(c, B, smoothstep(0.055, 0.03, abs(edge)));`,
  sprinkles: /* glsl */ `
      for (int i = 0; i < 2; i++) {
        vec4 bit = scattered(uv * s * 3.6 + 4.3 * float(i), 0.45);
        float a = 6.2832 * bit.w;
        vec2 q = vec2(cos(a) * bit.x + sin(a) * bit.y, cos(a) * bit.y - sin(a) * bit.x);
        q.x -= clamp(q.x, -0.14, 0.14);
        float who = fract(bit.z * 5.0);
        c = mix(c, who < 0.25 ? A : who < 0.5 ? B : rainbow(bit.z * 3.0), smoothstep(0.085, 0.055, length(q)));
      }`,
  ribs: /* glsl */ `
      float rib = abs(sin(uv.x * 2.6 * s));
      c *= 0.72 + 0.36 * smoothstep(0.0, 0.8, rib);
      c = mix(c, A, 0.75 * smoothstep(0.22, 0.0, rib));
      c = mix(c, B, 0.4 * smoothstep(0.93, 1.0, rib));`,
  dew: /* glsl */ `
      for (int i = 0; i < 2; i++) {
        float m = float(i);
        vec4 bit = scattered(uv * s * (2.2 + 1.7 * m) + 2.9 * m + vec2(0.0, 0.12 * t * m), 0.45);
        float r = length(bit.xy) / (0.16 + 0.14 * bit.z);
        if (r < 1.0) {
          c = mix(c, A, 0.35 + 0.4 * r * r * r);
          c = mix(c, vec3(1.0), smoothstep(0.34, 0.2, length(bit.xy / (0.16 + 0.14 * bit.z) - vec2(-0.35, 0.4))));
          c = mix(c, B, 0.5 * smoothstep(0.6, 0.9, r) * smoothstep(0.0, -0.5, bit.y));
        }
      }`,
  bars: /* glsl */ `
      vec2 g = vec2(uv.x * 4.2 * s, uv.y * 5.5 * s);
      float col = floor(g.x);
      float high = 0.5 + 0.5 * sin(uClock * (2.4 + 3.0 * hash2(vec2(col, 1.0))) + 9.0 * hash2(vec2(col, 2.0)));
      float row = floor(g.y);
      float on = step(row / (5.5 * s), -1.0 + 1.9 * high);
      vec2 q = abs(fract(g) - 0.5);
      float key = smoothstep(0.44, 0.38, q.x) * smoothstep(0.4, 0.33, q.y);
      c = mix(c, mix(A, B, smoothstep(-1.0, 0.8, uv.y)), key * mix(0.14, 1.0, on));
      own = on * key;`,
  halftone: /* glsl */ `
      float light = 0.5 + 0.5 * dot(n, normalize(LAMP));
      vec2 g = mat2(0.7071, 0.7071, -0.7071, 0.7071) * uv * s * 6.5;
      float d = length(fract(g) - 0.5);
      c = mix(c, B, smoothstep(0.82, 0.84, light));
      c = mix(c, A, smoothstep(0.03, -0.03, d - 0.62 * (0.92 - light)));`,
  screen: /* glsl */ `
      c *= 0.72 + 0.28 * step(0.45, fract(at.y * 9.0 * s - 0.7 * t));
      float sweep = smoothstep(0.35, 0.0, abs(at.y - 3.4 * fract(0.22 * t) + 1.7));
      c = mix(c, B, 0.45 * sweep);
      c = mix(c, A, 0.4 * smoothstep(0.75, 0.2, n.z));
      c *= 0.94 + 0.06 * sin(uClock * 31.0);
      own = 0.7;`,
  fibres: /* glsl */ `
      float lock = noise3(vec3(uv.x * 15.0 * s, uv.y * 2.4 * s + 0.8 * sin(5.0 * uv.x), at.z * 2.0));
      float fine = noise3(vec3(uv.x * 34.0 * s, uv.y * 5.0 * s, 4.0));
      c = mix(c, A, 0.65 * smoothstep(0.52, 0.2, lock));
      c = mix(c, B, 0.6 * smoothstep(0.55, 0.85, 0.6 * lock + 0.4 * fine));`,
  banded: /* glsl */ `
      float y = at.y * s + 0.13 * at.x + 0.05 * sin(6.0 * at.x + t);
      float w = sin(7.0 * y) + 0.5 * sin(17.0 * y + 1.0);
      c = mix(c, A, smoothstep(0.1, 0.35, w));
      c = mix(c, B, smoothstep(0.95, 1.25, w));`,
  stars: /* glsl */ `
      vec4 bit = scattered(uv * s * 2.7, 0.35);
      vec2 q = abs(bit.xy) / (0.24 + 0.12 * bit.z);
      float d = sqrt(q.x) + sqrt(q.y) - 1.0;
      c = mix(c, bit.w < 0.5 ? A : B, smoothstep(0.1, -0.1, d) * (0.65 + 0.35 * sin(2.0 * uClock + 30.0 * bit.z)));
      own = 0.3;`,
} as const;
export type Surface = keyof typeof CLOUDED | keyof typeof CELLED | keyof typeof DRAWN;

const BALL = /* glsl */ `
      vec2 w = q - 0.32 * look;
      vec3 ball = mix(uEyeB, uEyeB * 0.8, smoothstep(0.4, 1.0, r));
      ball = mix(ball, uEyeA, 1.0 - smoothstep(0.52 - soft, 0.52 + soft, length(w)));
      ball = mix(ball, vec3(1.0), 1.0 - smoothstep(0.16 - soft, 0.16 + soft, length(w - vec2(-0.18, 0.22))));
      lay(uEyeA * 0.6, (1.0 - smoothstep(1.12 - soft, 1.12 + soft, r)) * (1.0 - shut) * 0.5);
      lay(mix(ball, uEyeA * 0.7, shut), mask);`;

// The kinds of eyes. `lay` puts a colour over what is there. `q` is 1 at the
// eye's edge and `b` is the same pressed flat by a blink, `r` the length of
// `b`, `mask` the eye as its lids leave it, `shut` is 1 when it is closed, and
// `look` is where it looks.
const EYE_CODE = {
  glow: "lay(uEyeA, whole);",
  cartoon: BALL,
  // The third one is on its forehead.
  three: BALL,
  dot: /* glsl */ `
      vec3 ball = mix(uEyeA, uEyeB, 0.7 * smoothstep(0.0, -1.0, q.y) * smoothstep(1.0, 0.4, r));
      ball = mix(ball, vec3(1.0), (1.0 - smoothstep(0.3 - soft, 0.3 + soft, length(q - vec2(-0.3, 0.38)))) * (1.0 - shut));
      ball = mix(ball, vec3(1.0), 0.85 * (1.0 - smoothstep(0.14 - soft, 0.14 + soft, length(q - vec2(0.32, -0.36)))) * (1.0 - shut));
      lay(ball, mask);`,
  iris: /* glsl */ `
      vec3 ball = mix(uEyeB, uEyeA, smoothstep(-0.9, 0.7, q.y));
      ball = mix(ball, ball * 0.35, smoothstep(0.66, 0.95, r));
      vec2 w = q - 0.2 * look;
      ball = mix(ball, vec3(0.02, 0.02, 0.05), 1.0 - smoothstep(0.4 - soft, 0.4 + soft, length(w)));
      ball = mix(ball, vec3(1.0), (1.0 - smoothstep(0.24 - soft, 0.24 + soft, length(q - vec2(-0.34, 0.4)))) * (1.0 - shut));
      ball = mix(ball, vec3(1.0), 0.8 * (1.0 - smoothstep(0.12 - soft, 0.12 + soft, length(q - vec2(0.3, -0.4)))) * (1.0 - shut));
      lay(ball, mask);`,
  slit: /* glsl */ `
      vec3 ball = mix(uEyeA, uEyeB, smoothstep(0.15, 1.0, r));
      float wide = 0.2 * (1.0 - q.y * q.y);
      ball = mix(ball, vec3(0.02), 1.0 - smoothstep(wide - soft, wide + soft, abs(q.x - 0.25 * look.x)));
      ball = mix(ball, vec3(1.0), 0.8 * (1.0 - smoothstep(0.13 - soft, 0.13 + soft, length(q - vec2(-0.35, 0.42)))));
      lay(mix(ball, uEyeB, shut), mask);`,
  pixel: /* glsl */ `
      vec2 g = floor(b * 2.5 + 0.5);
      vec2 in_ = abs(fract(b * 2.5 + 0.5) - 0.5);
      float on = step(abs(g.x), 2.0) * step(abs(g.y), 2.0) * step(abs(g.x) + abs(g.y), 3.5);
      float hole = step(length(g - floor(1.2 * look + 0.5)), 0.6);
      lay(mix(uEyeA, uEyeB, hole), on * (1.0 - smoothstep(0.42, 0.5, max(in_.x, in_.y))));`,
  visor: /* glsl */ `
      // One dark window over both eyes, with a light for each.
      vec2 w = at - middle + uLookAt;
      vec2 half_ = vec2(0.5 * (rightAt.x - leftAt.x) + 1.9 * size.x, 1.75 * size.y);
      float d = roundBox(w, half_, min(half_.x, half_.y) * 0.9);
      float glass = 1.0 - smoothstep(-aa, aa, d);
      vec3 pane = mix(uEyeB, uEyeB * 2.2 + 0.05, smoothstep(-0.3, 1.0, w.y / half_.y));
      pane += 0.5 * smoothstep(0.1, 0.0, abs(w.x / half_.x + 0.55 + 0.3 * w.y / half_.y)) * vec3(0.6, 0.7, 0.8);
      float light = max(1.0 - smoothstep(0.78 - soft, 0.78 + soft, r), 0.65 * exp(-2.4 * max(r - 0.7, 0.0)));
      pane = mix(pane, uEyeA, light);
      lay(pane, glass);`,
  lens: /* glsl */ `
      vec3 ball = mix(uEyeB, uEyeB * 0.35, smoothstep(0.8, 0.7, r));
      float beat_ = 0.55 + 0.45 * sin(2.4 * uClock);
      ball = mix(ball, uEyeA, smoothstep(0.62, 0.5, r) * smoothstep(0.36, 0.46, r));
      ball = mix(ball, uEyeA, smoothstep(0.3, 0.0, length(q - 0.2 * look)) * beat_);
      ball = mix(ball, vec3(1.0), 0.9 * (1.0 - smoothstep(0.13 - soft, 0.13 + soft, length(q - vec2(-0.35, 0.4)))));
      lay(mix(ball, uEyeB, shut), mask);`,
  heart: /* glsl */ `
      float d = heart(b * (1.0 - 0.08 * sin(5.0 * uClock)), vec2(1.12), 0.0);
      lay(mix(uEyeA, uEyeB, smoothstep(0.5, -0.9, q.y)), 1.0 - smoothstep(-soft, soft, d));
      lay(vec3(1.0), 0.85 * (1.0 - smoothstep(0.17 - soft, 0.17 + soft, length(b - vec2(-0.45, 0.38)))) * (1.0 - shut));`,
  star: /* glsl */ `
      float a = 0.25 * sin(1.6 * uClock);
      float d = star(mat2(cos(a), sin(a), -sin(a), cos(a)) * b, vec2(1.12), 0.48);
      lay(mix(uEyeA, uEyeB, smoothstep(0.2, 1.0, r)), 1.0 - smoothstep(-soft, soft, d));`,
  cross: /* glsl */ `
      vec2 u = abs(vec2(b.x + b.y, b.x - b.y)) * 0.7071;
      float d = min(max(u.x - 1.05, u.y - 0.27), max(u.y - 1.05, u.x - 0.27));
      lay(uEyeA, 1.0 - smoothstep(-soft, soft, d));`,
  happy: /* glsl */ `
      float d = max(abs(length(vec2(q.x, q.y + 0.45)) - 0.9) - 0.2, -(q.y + 0.42));
      lay(uEyeA, 1.0 - smoothstep(-soft, soft, d));`,
  button: /* glsl */ `
      float hole = min(min(length(b - 0.26), length(b + 0.26)), min(length(b - vec2(0.26, -0.26)), length(b + vec2(0.26, -0.26))));
      vec3 ball = mix(uEyeA, uEyeA * 0.62, smoothstep(0.7, 0.76, r) * smoothstep(0.92, 0.86, r));
      ball *= 0.86 + 0.28 * smoothstep(-1.0, 1.0, q.y - q.x);
      ball = mix(ball, uEyeB, 1.0 - smoothstep(0.13 - soft, 0.13 + soft, hole));
      lay(ball, 1.0 - smoothstep(1.0 - soft, 1.0 + soft, r));`,
  hollow: /* glsl */ `
      float socket = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, length(b * vec2(1.0, 0.95)));
      lay(uEyeB, socket);
      float spark = length((q - 0.4 * look) * vec2(1.0, 1.0 / clamp(open, 0.15, 1.0)));
      lay(uEyeA, socket * clamp(1.0 - smoothstep(0.24, 0.32, spark) + 0.6 * exp(-3.2 * spark), 0.0, 1.0));`,
  angry: /* glsl */ `
      // A cut-out: flat above, falling towards the nose.
      float d = max(length(b * vec2(1.0, 0.95)) - 1.08, b.y - 0.42 - 0.5 * side * b.x);
      float mask_ = 1.0 - smoothstep(-soft, soft, d);
      float beat_ = 0.86 + 0.14 * sin(9.0 * uClock + 3.0 * sin(5.0 * uClock));
      lay(uEyeA, 0.5 * exp(-2.6 * max(d, 0.0)) * (1.0 - mask_));
      lay(mix(uEyeB, uEyeA, smoothstep(0.7, -0.7, q.y)) * beat_, mask_);`,
  ember: /* glsl */ `
      // Fire that streams up out of the eye.
      vec2 w = vec2(q.x - 0.16 * sin(9.0 * uClock + 3.0 * q.y) * max(q.y, 0.0), q.y);
      w.y = w.y > 0.0 ? w.y * 0.52 : w.y;
      float d = length(w * vec2(1.0 + 0.5 * max(q.y, 0.0), 1.0 / clamp(open, 0.2, 1.0))) - 0.92;
      lay(uEyeA, 0.7 * exp(-3.4 * max(d, 0.0)));
      lay(mix(uEyeA, uEyeB, smoothstep(0.0, -0.6, d)), 1.0 - smoothstep(-soft, soft, d));`,
  ring: /* glsl */ `
      float d = abs(r - 0.78) - 0.2;
      lay(uEyeA, 1.0 - smoothstep(-soft, soft, d));
      lay(uEyeB, 1.0 - smoothstep(0.2 - soft, 0.2 + soft, length(q - 0.25 * look)));`,
  gem: /* glsl */ `
      float d = abs(b.x) * 0.95 + abs(b.y) * 0.8 - 1.0;
      float cut = b.x * b.y > 0.0 ? 0.0 : 1.0;
      vec3 ball = mix(uEyeA, uEyeB, 0.35 + 0.4 * cut * step(0.0, b.y) + 0.25 * step(b.y, 0.0));
      ball = mix(ball, vec3(1.0), smoothstep(0.45, 0.35, abs(b.x) + abs(b.y)) * 0.6);
      lay(ball, 1.0 - smoothstep(-soft, soft, d));`,
  almond: /* glsl */ `
      // Large, dark and leaning, with one long reflection.
      float a = 0.5 * side;
      vec2 w = vec2(cos(a) * b.x + sin(a) * b.y, cos(a) * b.y - sin(a) * b.x);
      float d = length(w * vec2(1.0, 1.35)) - 1.05;
      vec3 ball = mix(uEyeA, uEyeB, 0.75 * smoothstep(0.1, -0.9, w.y));
      ball = mix(ball, vec3(1.0), 0.8 * smoothstep(0.24, 0.16, length((w - vec2(-0.25 * side, 0.36)) * vec2(0.7, 1.4))));
      lay(ball, 1.0 - smoothstep(-soft, soft, d));`,
} as const;
export type EyeKind = keyof typeof EYE_CODE;

const HEADER = /* glsl */ `
precision highp float;
uniform float uClock;
const vec3 LAMP = vec3(-0.46, 0.66, 0.6);

float smax(float a, float b, float k) {
  float h = clamp(0.5 - 0.5 * (b - a) / k, 0.0, 1.0);
  return mix(b, a, h) + k * h * (1.0 - h);
}
float smin(float a, float b, float k) { return -smax(-a, -b, k); }
float roundBox(vec2 p, vec2 half_, float radius) {
  vec2 q = abs(p) - half_ + radius;
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
}
float ovalDistance(vec2 q, vec2 b) {
  float near_ = length(q / b);
  return near_ < 0.05 ? -min(b.x, b.y) : near_ * (near_ - 1.0) / length(q / (b * b));
}
`;

const NOISE = /* glsl */ `
float random3(vec3 p) {
  p = fract(p * 0.1031);
  p += dot(p, p.zyx + 31.32);
  return fract((p.x + p.y) * p.z);
}

float noise3(vec3 p) {
  vec3 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  vec2 o = vec2(0.0, 1.0);
  return mix(
    mix(mix(random3(i), random3(i + o.yxx), f.x), mix(random3(i + o.xyx), random3(i + o.yyx), f.x), f.y),
    mix(mix(random3(i + o.xxy), random3(i + o.yxy), f.x), mix(random3(i + o.xyy), random3(i + o.yyy), f.x), f.y), f.z);
}

float cloudy(vec3 p) {
  float sum = 0.0, size = 0.53;
  for (int i = 0; i < 4; i++) {
    sum += size * noise3(p);
    p = p * 2.03 + 7.1;
    size *= 0.5;
  }
  return sum;
}
`;

const CELLS = /* glsl */ `
// The nearest cell: how far its middle is, how far its edge is, and two numbers of its own.
vec4 cellAt(vec3 p) {
  vec3 i = floor(p), f = fract(p);
  float one = 9.0, two = 9.0;
  vec3 id = vec3(0.0);
  for (int x = -1; x <= 1; x++) for (int y = -1; y <= 1; y++) for (int z = -1; z <= 1; z++) {
    vec3 c = vec3(float(x), float(y), float(z));
    vec3 who = i + c;
    vec3 to = c + 0.15 + 0.7 * vec3(random3(who), random3(who + 19.7), random3(who + 41.3)) - f;
    float d = dot(to, to);
    if (d < one) { two = one; one = d; id = who; } else if (d < two) two = d;
  }
  return vec4(sqrt(one), sqrt(two) - sqrt(one), random3(id + 3.7), random3(id + 77.1));
}
`;

/** Over the whole picture. */
export const WHOLE = /* glsl */ `
attribute vec2 aCorner;
void main() { gl_Position = vec4(aCorner, 0.0, 1.0); }
`;

/** Puts a picture over what is there. */
export const COPY = /* glsl */ `
precision highp float;
uniform sampler2D uLayer;
uniform vec2 uRes;
void main() { gl_FragColor = texture2D(uLayer, gl_FragCoord.xy / uRes); }
`;

/** Lets what is there run out towards the edges of the picture. */
export const EDGES = /* glsl */ `
precision highp float;
uniform vec2 uRes;
uniform float uAmount;
void main() {
  vec2 room = min(gl_FragCoord.xy, uRes - gl_FragCoord.xy) / min(uRes.x, uRes.y);
  gl_FragColor = vec4(mix(1.0, smoothstep(0.0, 0.06, min(room.x, room.y)), uAmount));
}
`;

const PLACES = /* glsl */ `
uniform vec2 uRes;
uniform sampler2D uLayer;   // the head or the body as visi draws it
uniform sampler2D uPlaces;  // where on it each pixel is
uniform sampler2D uFacing;  // which way it faces there: the head across and up, and the body across

float unpacked(vec2 v) { return (v.x * 65280.0 + v.y * 255.0) / 65535.0 - 0.5; }
`;

/** Dresses the head or the body in a surface and lights it. */
export function dressIn(kind: Surface) {
  const clouded = kind in CLOUDED;
  const celled = kind in CELLED;
  const code = clouded ? CLOUDED[kind as keyof typeof CLOUDED] : celled ? CELLED[kind as keyof typeof CELLED] : DRAWN[kind as keyof typeof DRAWN];
  // How the clouds of some of them are stretched, and which way they go.
  const stretch = kind === "wood" ? "vec3(1.0, 0.22, 1.0)" : kind === "tiger" || kind === "zebra" ? "vec3(0.9, 0.5, 0.9)" : kind === "flames" ? "vec3(1.0, 0.65, 1.0)" : "vec3(1.0)";
  const drift = kind === "flames" ? "vec3(0.0, -t, 0.0)" : kind === "clouds" || kind === "earth" ? "vec3(0.25 * t, 0.0, 0.0)" : "vec3(0.0, 0.0, 0.2 * t)";
  return /* glsl */ `
${HEADER}${NOISE}${celled ? CELLS : ""}${PLACES}
uniform sampler2D uOutline; // visi's own widths of the head
uniform float uPart;        // 0 the head, 1 the body
uniform vec4 uHead;         // the head's half width, half height, turning point and depth
uniform vec2 uStretch;      // how much wider and taller than at rest it is
uniform float uRange;       // what a stored 1 stands for
uniform vec3 uCover;        // how fine, how much of it, and how fast
uniform vec3 uCoverA;
uniform vec3 uCoverB;
uniform vec4 uShade;        // shading, shine, how tight the shine is, light along the rim
uniform vec3 uRimTone;
uniform float uSolid;
uniform float uGrain;       // a pixel, in the surface's units

float hash2(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * 0.1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
vec3 rainbow(float h) { return clamp(0.56 + 0.5 * cos(6.2832 * (h + vec3(0.0, 0.67, 0.33))), 0.0, 1.0); }

// One thing in each square of a grid, at a place of its own: the way to it, and two numbers.
vec4 scattered(vec2 uv, float room) {
  vec2 id = floor(uv);
  vec2 own = vec2(hash2(id + 5.3), hash2(id + 91.7));
  return vec4(fract(uv) - 0.5 - (own - 0.5) * room, own.x, fract(own.y * 7.13 + own.x));
}

void main() {
  vec2 pixel = gl_FragCoord.xy / uRes;
  vec4 layer = texture2D(uLayer, pixel);
  if (layer.a < 0.003) discard;
  vec4 packed_ = texture2D(uPlaces, pixel);
  vec4 facing = texture2D(uFacing, pixel) * 2.0 - 1.0;
  vec2 place = vec2(unpacked(packed_.rg), unpacked(packed_.ba));
  vec3 at, n;
  vec2 uv;
  if (uPart < 0.5) {
    place.y = uHead.z + (place.y - uHead.z) / uStretch.y;
    place.x /= uStretch.x;
    vec4 row = texture2D(uOutline, vec2(mix(0.5, 511.5, clamp(0.5 + 0.5 * place.y / uHead.y, 0.0, 1.0)) / 512.0, 1.0 / 6.0));
    float wide = (row.r * 65280.0 + row.g * 255.0) / 65535.0 * uRange;
    at = vec3(place, uHead.w * sqrt(max(wide - place.x * place.x, 0.0))) / 0.12;
    uv = vec2(1.25 * atan(at.x, max(at.z, 0.05)), at.y);
    n = vec3(facing.xy, sqrt(max(1.0 - dot(facing.xy, facing.xy), 0.0)));
  } else {
    at = vec3(2.0 * place / 0.12, 0.0);
    uv = at.xy;
    n = normalize(vec3(0.85 * facing.z, 0.12, sqrt(max(1.0 - 0.72 * facing.z * facing.z, 0.1))));
  }
  vec3 plain = layer.rgb / layer.a;
  vec3 c = plain, A = uCoverA, B = uCoverB;
  float own = 0.0, s = uCover.x, t = uClock * uCover.z, px = uGrain;
  {
${clouded ? `      vec3 pos = at * s * ${stretch} + ${drift};
      float f = cloudy(pos);
      float g = cloudy(pos * 1.7 + 3.0 * f + vec3(0.0, 0.0, 9.0));` : celled ? "      vec4 cell = cellAt(at * s * 1.6);" : ""}
${code}
  }
  c = mix(plain, c, uCover.y);
  own *= uCover.y;
  vec3 lamp = normalize(LAMP);
  vec3 lit = c * mix(1.0, 0.5 + 0.66 * max(dot(n, lamp), 0.0) + 0.12 * max(n.y, 0.0), uShade.x);
  lit += uShade.y * pow(max(dot(n, normalize(lamp + vec3(0.0, 0.0, 1.0))), 0.0), uShade.z);
  lit += uShade.w * uRimTone * pow(1.0 - clamp(n.z, 0.0, 1.0), 2.6);
  gl_FragColor = vec4(clamp(mix(lit, c, own), 0.0, 1.0), 1.0) * layer.a * uSolid;
}
`;
}

const shapeFunction = (name: Shape) => /* glsl */ `
float ${name}(vec2 q, vec2 b, float k) {
      float least = min(b.x, b.y);
      ${SHAPE_CODE[name]}
}
`;

/** Draws both eyes over the head. */
export function eyesOf(kind: EyeKind) {
  return /* glsl */ `
${HEADER}${kind === "heart" || kind === "star" ? shapeFunction(kind) : ""}${PLACES}
uniform vec4 uEye;       // visi's own: the eye's place on the head, half width and half height
uniform float uPill;     // 0 oval eyes, 1 pills with round ends
uniform float uEyeSize;
uniform vec4 uEyeForm;   // width, height, how far the outer corner is raised, how much larger the right eye is
uniform vec4 uLids;
uniform vec4 uEyesAt;    // the middle of the left and of the right eye
uniform vec2 uLookAt;    // how far they have slid across the face
uniform vec2 uOpened;    // how far each is open
uniform float uSwell;    // how much larger than at rest
uniform float uGlow;
uniform float uShines;   // how much the glow of a skin's eyes is
uniform vec3 uEyeA;
uniform vec3 uEyeB;
uniform float uGrain;    // a pixel, in units

vec4 gLaid;
void lay(vec3 colour, float solid) {
  solid = clamp(solid, 0.0, 1.0);
  gLaid = vec4(clamp(colour, 0.0, 1.0) * solid, solid) + gLaid * (1.0 - solid);
}

// One eye as visi draws it: the solid core in x and the glow round it in y.
vec2 eye(vec2 at, float side, float open, float aa) {
  vec2 own = uEye.zw * uEyeSize * (1.0 + uEyeForm.w * (side > 0.0 ? 1.0 : -0.4));
  float mean = sqrt(own.x * own.y);
  float lean = -side * uEyeForm.z * open;
  float c = cos(lean), s = sin(lean);
  at = mat2(c, s, -s, c) * at;
  vec2 half_ = vec2(mix(max(own.x, 1.2 * mean), own.x * uEyeForm.x, open), mix(0.16 * mean, own.y * uEyeForm.y, open));
  float box = roundBox(at, half_, min(half_.x, half_.y));
  float oval = (length(at / half_) - 1.0) * min(half_.x, half_.y);
  float awake = smoothstep(0.2, 0.8, open);
  float d = mix(box, mix(oval, box, uPill), awake);
  float out_ = side * at.x / own.x;
  float rise = own.y / 1.22;
  float upper = at.y - rise * (mix(2.0, uLids.x, awake) + uLids.y * out_);
  float lower = rise * (uLids.w * out_ - mix(2.0, uLids.z, awake)) - at.y;
  float blend = 0.25 * min(own.x, rise);
  d = smax(smax(d, upper, blend), lower, blend);
  return vec2(1.0 - smoothstep(-aa, aa, d), exp(-max(d, 0.0) / (0.6 * mean)));
}

void main() {
  vec2 pixel = gl_FragCoord.xy / uRes;
  vec4 layer = texture2D(uLayer, pixel);
  if (layer.a < 0.02) discard;
  vec4 packed_ = texture2D(uPlaces, pixel);
  vec2 at = vec2(unpacked(packed_.rg), unpacked(packed_.ba));
  vec2 facing = texture2D(uFacing, pixel).xy * 2.0 - 1.0;
  float aa = 1.5 * uGrain;
  gLaid = vec4(0.0);
  vec2 leftAt = uEyesAt.xy, rightAt = uEyesAt.zw;
  vec2 left = eye((at - leftAt) / uSwell, -1.0, uOpened.x, aa);
  vec2 right = eye((at - rightAt) / uSwell, 1.0, uOpened.y, aa);
  float whole = max(left.x, right.x);
  lay(uEyeA, 0.75 * uShines * max(left.y, right.y) * uGlow * sqrt(max(1.0 - dot(facing, facing), 0.0)));
  vec2 middle = 0.5 * (leftAt + rightAt);
  float side = at.x < middle.x ? -1.0 : 1.0;
  float open = side < 0.0 ? uOpened.x : uOpened.y;
  vec2 size = uEye.zw * uEyeSize * uEyeForm.xy * uSwell;
  vec2 e = at - (side < 0.0 ? leftAt : rightAt);
  vec2 look = clamp(uLookAt / size, -1.0, 1.0);
  bool third = ${kind === "three"} && at.y > middle.y + 1.05 * size.y;
  if (third) {
    e = at - middle - vec2(0.0, 2.1 * size.y);
    open = min(uOpened.x, uOpened.y);
  }
  vec2 q = e / size;
  vec2 b = vec2(q.x, q.y / clamp(open, 0.1, 1.2));
  float soft = 1.3 * aa / min(size.x, size.y);
  float r = length(b);
  float mask = third ? 1.0 - smoothstep(1.0 - soft, 1.0 + soft, r) : whole;
  float shut = smoothstep(0.35, 0.1, open);
  {
${EYE_CODE[kind]}
  }
  gl_FragColor = gLaid * smoothstep(0.0, 0.5, layer.a);
}
`;
}

/** The corners of a piece, which carry all there is to know of it. */
export const PIECE_CORNERS = /* glsl */ `
attribute vec2 aSpot;   // in the picture, in the figure's units
attribute vec4 aAt;     // where on the piece it is, and the cosine and sine of its turn
attribute vec4 aOf;     // half width, half height, shape, and the shape's own number
attribute vec4 aTone;   // first colour, and how solid it is
attribute vec4 aDeep;   // second colour, and 10 x layer + finish
uniform vec3 uAcross;   // from the figure's units to the picture
uniform vec3 uUp;
varying vec4 vAt;
varying vec4 vOf;
varying vec4 vTone;
varying vec4 vDeep;
void main() {
  vAt = aAt;
  vOf = aOf;
  vTone = aTone;
  vDeep = aDeep;
  gl_Position = vec4(dot(uAcross, vec3(aSpot, 1.0)), dot(uUp, vec3(aSpot, 1.0)), 0.0, 1.0);
}
`;

const finish = (name: Finish) => `finish == ${FINISHES.indexOf(name)}.0`;
const layer = (name: Layer) => `layer == ${LAYERS.indexOf(name)}.0`;

/** One piece. */
export const PIECE = /* glsl */ `
${HEADER}
uniform sampler2D uHeadLayer;
uniform sampler2D uBodyLayer;
uniform vec2 uRes;
uniform float uGrain;   // a pixel, in units
varying vec4 vAt;
varying vec4 vOf;
varying vec4 vTone;
varying vec4 vDeep;

float line(vec2 q, vec2 a, vec2 c) {
  vec2 to = q - a, way = c - a;
  return length(to - way * clamp(dot(to, way) / dot(way, way), 0.0, 1.0));
}

float pieceDistance(vec2 q, vec2 b, float kind, float k) {
  float least = min(b.x, b.y);
${SHAPES.map((name, i) => `  if (kind < ${i}.5) {\n      ${SHAPE_CODE[name]}\n  }`).join("\n")}
  return 1.0;
}

void main() {
  vec2 q = vAt.xy;
  float px = 1.5 * uGrain;
  float d = pieceDistance(q, vOf.xy, vOf.z, vOf.w);
  float layer = floor(vDeep.w / 10.0 + 0.01);
  float finish = floor(vDeep.w - 10.0 * layer + 0.5);
  float least = min(vOf.x, vOf.y);
  float solid = 1.0 - smoothstep(-px, 0.4 * px, d);
  vec2 u = clamp(q / vOf.xy, -1.0, 1.0);
  // It is lit as if it were blown up from its outline.
  vec2 bulge = 0.86 * u;
  bulge = vec2(vAt.z * bulge.x - vAt.w * bulge.y, vAt.w * bulge.x + vAt.z * bulge.y);
  vec3 n = normalize(vec3(bulge, sqrt(max(1.0 - dot(bulge, bulge), 0.08))));
  vec3 lamp = normalize(LAMP);
  float shine = pow(max(dot(n, normalize(lamp + vec3(0.0, 0.0, 1.0))), 0.0), 26.0);
  float edge = smoothstep(-0.35 * least, 0.0, d);
  vec3 tone = vTone.rgb, deep = vDeep.rgb, c = tone;
  if (${finish("glow")}) {
    c = mix(tone, deep, smoothstep(0.0, -0.7 * least, d));
    solid = max(solid, 0.55 * exp(-max(d, 0.0) / 0.011));
  } else if (${finish("metal")}) {
    float up = n.y + 0.4 * n.x;
    c = mix(deep, tone, smoothstep(-0.8, 0.35, up));
    c = mix(c, vec3(1.0), 0.7 * smoothstep(0.13, 0.0, abs(up - 0.42)));
    c *= 1.0 - 0.3 * edge * smoothstep(0.2, -0.6, n.y);
  } else if (${finish("glass")}) {
    c = mix(tone, deep, edge);
    float spot = smoothstep(0.3, 0.12, length(u - vec2(-0.42, 0.45)));
    c = mix(c, vec3(1.0), spot);
    solid *= max(mix(0.3, 0.85, edge * edge), 0.8 * spot);
  } else if (${finish("aura")}) {
    // A light that runs out towards its edge.
    float near_ = max(1.0 - length(q / vOf.xy), 0.0);
    c = mix(tone, deep, near_);
    solid = near_ * near_ * (3.0 - 2.0 * near_);
  } else if (!(${finish("flat")})) {
    if (${finish("inner")}) c = mix(tone, deep, smoothstep(-0.26 * least, -0.36 * least, d));
    else if (${finish("stripes")}) c = mix(tone, deep, smoothstep(-0.08, 0.08, sin(8.5 * u.y + 2.0 * u.x)));
    else c = mix(deep, tone, smoothstep(-0.95, 0.75, u.y));
    c *= 0.74 + 0.36 * dot(n, lamp);
    c *= 1.0 - 0.2 * edge;
    c += 0.24 * shine;
  }
  solid *= vTone.a;
  vec2 pixel = gl_FragCoord.xy / uRes;
  float head = texture2D(uHeadLayer, pixel).a;
  if (${layer("face")}) solid *= head;
  // Before the head it throws a soft shadow, but only on the figure.
  float shadow = (${layer("front")} || ${layer("over")}) && finish != ${FINISHES.indexOf("glow")}.0 && finish != ${FINISHES.indexOf("glass")}.0 && finish != ${FINISHES.indexOf("aura")}.0
    ? 0.32 * vTone.a * exp(-max(d, 0.0) / 0.009) * max(head, texture2D(uBodyLayer, pixel).a) : 0.0;
  gl_FragColor = vec4(clamp(c, 0.0, 1.0) * solid, solid + shadow * (1.0 - solid));
}
`;
