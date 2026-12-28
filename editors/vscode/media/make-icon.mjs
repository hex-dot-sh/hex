// Draws media/icon.png (the marketplace icon) from the shapes below, with no
// image library: node media/make-icon.mjs. media/icon.svg has the same shapes.
import { deflateSync, crc32 } from "node:zlib";
import { writeFileSync } from "node:fs";

const SIZE = 256;
const SAMPLES = 4; // 4x4 samples per pixel, for smooth edges
const BACKGROUND = [0x14, 0x16, 0x1c];
const MARK = [0xf8, 0xf7, 0xf3];

const roundedSquare = (x, y) => {
  const r = 48;
  const cx = Math.min(Math.max(x, r), SIZE - r);
  const cy = Math.min(Math.max(y, r), SIZE - r);
  return (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
};
// The mark of Hex, as in site/web/public/favicon.svg: one arm in a box of
// 64x64 with its centre at 32,32, drawn six times, the first turned by 30 degrees. Each step is the end of a
// line, or the control points and the end of a curve.
const ARM = [
  [30.6, 32], [29.2, 17], [28.8, 11.8, 27.2, 9.2, 23, 8.2], [23.4, 4.8],
  [32, 6.6, 40.6, 4.8], [41, 8.2], [36.8, 9.2, 35.2, 11.8, 34.8, 17], [33.4, 32],
];
const SCALE = 3.2; // pixels of the icon per unit of that box
const HUB = 2.6; // the radius of the dot where the arms meet

// The arm as a polygon, with each curve cut into short lines.
const arm = [];
for (const step of ARM) {
  const end = step.slice(-2);
  if (step.length > 2) {
    const points = [arm.at(-1), ...Array.from({ length: step.length / 2 }, (_, i) => step.slice(2 * i, 2 * i + 2))];
    for (let n = 1; n < 24; n++) {
      let at = points;
      while (at.length > 1) {
        at = at.slice(1).map((p, i) => p.map((v, k) => at[i][k] + ((v - at[i][k]) * n) / 24));
      }
      arm.push(at[0]);
    }
  }
  arm.push(end);
}
const inArm = (x, y) => {
  let inside = false;
  for (let i = 0, j = arm.length - 1; i < arm.length; j = i++) {
    const [ax, ay] = arm[i];
    const [bx, by] = arm[j];
    if (ay > y !== by > y && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) inside = !inside;
  }
  return inside;
};
const turns = [0, 1, 2, 3, 4, 5].map((n) => Math.PI / 6 + (n * Math.PI) / 3).map((a) => [Math.cos(a), Math.sin(a)]);
const mark = (px, py) => {
  const x = (px - SIZE / 2) / SCALE;
  const y = (py - SIZE / 2) / SCALE;
  if (x * x + y * y <= HUB * HUB) return true;
  return turns.some(([c, s]) => inArm(32 + x * c + y * s, 32 - x * s + y * c));
};

/** The colour at a point, or null outside the icon. */
function shade(x, y) {
  if (!roundedSquare(x, y)) return null;
  if (mark(x, y)) return MARK;
  return BACKGROUND;
}

const raw = Buffer.alloc(SIZE * (SIZE * 4 + 1));
for (let py = 0; py < SIZE; py++) {
  raw[py * (SIZE * 4 + 1)] = 0; // filter: none
  for (let px = 0; px < SIZE; px++) {
    let r = 0, g = 0, b = 0, hit = 0;
    for (let sy = 0; sy < SAMPLES; sy++) {
      for (let sx = 0; sx < SAMPLES; sx++) {
        const c = shade(px + (sx + 0.5) / SAMPLES, py + (sy + 0.5) / SAMPLES);
        if (c) { r += c[0]; g += c[1]; b += c[2]; hit++; }
      }
    }
    const at = py * (SIZE * 4 + 1) + 1 + px * 4;
    if (hit) {
      raw[at] = Math.round(r / hit);
      raw[at + 1] = Math.round(g / hit);
      raw[at + 2] = Math.round(b / hit);
    }
    raw[at + 3] = Math.round((255 * hit) / (SAMPLES * SAMPLES));
  }
}

const chunk = (type, data) => {
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), body.length + 4);
  return out;
};
const header = Buffer.alloc(13);
header.writeUInt32BE(SIZE, 0);
header.writeUInt32BE(SIZE, 4);
header.set([8, 6, 0, 0, 0], 8); // 8 bits, RGBA
writeFileSync(
  new URL("icon.png", import.meta.url),
  Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]),
);
