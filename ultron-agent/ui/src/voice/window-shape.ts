/** Left, top, width and height in pixels of the page. */
export type Box = [number, number, number, number];

/** The face is measured on a grid this many cells wide. */
const CELLS = 44;
/** Cells of room around it, for how far a hand moves until the window has followed. */
const ROOM = 4;
/** Milliseconds between two looks, and how many of them a place stays in the shape. */
const EVERY = 30;
const KEEP = 5;

/**
 * Follows the outline of the face as it is drawn. `look` gives the boxes that
 * cover it and nothing else, or nothing when it is too early to look again.
 * Call it right after a frame is drawn, while the picture is still there.
 */
export function outlineOf(canvas: HTMLCanvasElement) {
  const small = document.createElement("canvas");
  small.width = small.height = CELLS;
  const paper = small.getContext("2d", { willReadFrequently: true })!;
  // How many more looks each cell stays.
  const stays = new Uint8Array(CELLS * CELLS);
  let last = -Infinity;

  return {
    look(now = performance.now()): Box[] | undefined {
      if (now - last < EVERY) return undefined;
      last = now;
      paper.clearRect(0, 0, CELLS, CELLS);
      paper.drawImage(canvas, 0, 0, CELLS, CELLS);
      const { data } = paper.getImageData(0, 0, CELLS, CELLS);
      for (let i = 0; i < stays.length; i++) if (stays[i]!) stays[i]!--;
      for (let y = 0; y < CELLS; y++)
        for (let x = 0; x < CELLS; x++) {
          if (data[(y * CELLS + x) * 4 + 3]! < 6) continue;
          for (let dy = -ROOM; dy <= ROOM; dy++)
            for (let dx = -ROOM; dx <= ROOM; dx++) {
              const [a, b] = [x + dx, y + dy];
              if (dx * dx + dy * dy <= ROOM * ROOM + 1 && a >= 0 && b >= 0 && a < CELLS && b < CELLS) stays[b * CELLS + a] = KEEP;
            }
        }

      const box = canvas.getBoundingClientRect();
      const cell = box.width / CELLS;
      const boxes: Box[] = [];
      let above: string | undefined;
      let rows: Box[] = [];
      for (let y = 0; y < CELLS; y++) {
        const runs: [number, number][] = [];
        for (let x = 0; x < CELLS; x++) {
          if (!stays[y * CELLS + x]) continue;
          const from = x;
          while (x < CELLS && stays[y * CELLS + x]) x++;
          runs.push([from, x]);
        }
        // Rows alike are one box, so the list stays short.
        const key = runs.join(" ");
        if (key === above) for (const row of rows) row[3] += cell;
        else {
          rows = runs.map(([from, to]) => [box.left + from * cell, box.top + y * cell, (to - from) * cell, cell]);
          boxes.push(...rows);
        }
        above = key;
      }
      return boxes;
    },
  };
}
