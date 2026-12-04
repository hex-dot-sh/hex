// Draws media/icon.png (the marketplace icon) from the shapes below, with no
// image library: node media/make-icon.mjs. media/icon.svg has the same shapes.
import { deflateSync, crc32 } from "node:zlib";
import { writeFileSync } from "node:fs";

const SIZE = 256;
const SAMPLES = 4; // 4x4 samples per pixel, for smooth edges
const BACKGROUND = [0x14, 0x16, 0x1c];
const RING = [0xf5, 0xa6, 0x23];
const LETTER = [0xf4, 0xf1, 0xea];

const roundedSquare = (x, y) => {
  const r = 48;
  const cx = Math.min(Math.max(x, r), SIZE - r);
  const cy = Math.min(Math.max(y, r), SIZE - r);
  return (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
};
// A regular hexagon with a flat top and circumradius `radius`.
const hexagon = (radius) => (x, y) => {
  const dx = Math.abs(x - SIZE / 2);
  const dy = Math.abs(y - SIZE / 2);
  return dy <= radius && (dx * Math.sqrt(3)) / 2 + dy / 2 <= (radius * Math.sqrt(3)) / 2;
};
const outer = hexagon(92);
const inner = hexagon(78);
const rect = (x0, y0, x1, y1) => (x, y) => x >= x0 && x < x1 && y >= y0 && y < y1;
const letter = [rect(98, 90, 114, 166), rect(142, 90, 158, 166), rect(98, 120, 158, 136)];

/** The colour at a point, or null outside the icon. */
function shade(x, y) {
  if (!roundedSquare(x, y)) return null;
  if (letter.some((part) => part(x, y))) return LETTER;
  if (outer(x, y) && !inner(x, y)) return RING;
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
