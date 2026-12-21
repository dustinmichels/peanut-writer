// Where each word of a cloud goes (after wordcloudy's cloudLayout): biggest
// first, each in the free gap nearest the middle, in an oval the shape of
// the box it's drawn in; then the whole cloud scaled to fit that box.

import type { WordFrequency } from "./words";

export interface PlacedWord extends WordFrequency {
  size: number; // font size, px
  x: number; // its baseline's middle, from the box's center
  y: number;
}

interface Box {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

// nearestGap finds room for a width × height word among boxes (sorted by
// left). A gap can first open only at the top or bottom of a placed word,
// so it scans those rows, merging occupied spans from left to right.
function nearestGap(
  boxes: Box[],
  width: number,
  height: number,
  aspect: number,
  random: () => number,
): Box {
  let best = Infinity;
  let x = 0;
  let y = 0;
  function scan(top: number) {
    const bottom = top + height;
    const dy = Math.max(bottom, -top);
    if (dy * dy >= best) return;
    let left = -Infinity;
    function consider(right: number) {
      if (right - left < width) return;
      const start = Math.max(left, Math.min(-width / 2, right - width));
      const dx = Math.max(start + width, -start) / aspect;
      const score = (dx * dx + dy * dy) * (1 + random() * 0.06);
      if (score < best) {
        best = score;
        x = start;
        y = top;
      }
    }
    for (const box of boxes) {
      if (box.bottom <= top || box.top >= bottom) continue;
      consider(box.left);
      left = Math.max(left, box.right);
    }
    consider(Infinity);
  }
  scan(-height / 2);
  for (const box of boxes) {
    scan(box.top - height);
    scan(box.bottom);
  }
  return { left: x, top: y, right: x + width, bottom: y + height };
}

// layoutCloud places words (most frequent first) to fill a width × height
// box, measuring them in font with ctx; seed picks among equally good spots.
export function layoutCloud(
  words: WordFrequency[],
  width: number,
  height: number,
  seed: number,
  font: string,
  ctx: CanvasRenderingContext2D,
): PlacedWord[] {
  if (!words.length || !width || !height) return [];
  const random = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
  const peak = Math.log(words[0].value);
  const boxes: Box[] = [];
  ctx.textAlign = "center";
  const placed = words.map((word) => {
    const size = peak ? Math.round(30 + (70 * Math.log(word.value)) / peak) : 60;
    ctx.font = `bold ${size}px ${font}`;
    const m = ctx.measureText(word.text);
    const [l, r] = [m.actualBoundingBoxLeft, m.actualBoundingBoxRight];
    const [a, d] = [m.actualBoundingBoxAscent, m.actualBoundingBoxDescent];
    const gap = Math.ceil(size * 0.14) + 5;
    const box = nearestGap(
      boxes,
      Math.ceil(l + r) + gap,
      Math.ceil(a + d) + gap,
      width / height,
      random,
    );
    const i = boxes.findIndex((other) => other.left > box.left);
    boxes.splice(i < 0 ? boxes.length : i, 0, box);
    // SVG places text by its baseline, not the middle of its ink.
    return {
      ...word,
      size,
      x: (box.left + box.right + l - r) / 2,
      y: (box.top + box.bottom + a - d) / 2,
    };
  });
  const left = boxes[0].left;
  const right = Math.max(...boxes.map((b) => b.right));
  const top = Math.min(...boxes.map((b) => b.top));
  const bottom = Math.max(...boxes.map((b) => b.bottom));
  const scale = Math.min(
    (width * 0.96) / (right - left),
    (height * 0.96) / (bottom - top),
    (height * 0.45) / placed[0].size,
  );
  for (const w of placed) {
    w.x = (w.x - (left + right) / 2) * scale;
    w.y = (w.y - (top + bottom) / 2) * scale;
    w.size *= scale;
  }
  return placed;
}
