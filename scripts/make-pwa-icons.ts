// Génère les icônes PNG 192 et 512 de la PWA (cassette sur fond sombre).
// Chrome exige des icônes raster pour proposer l'installation.

import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { deflateSync } from "node:zlib";

type Rgba = [number, number, number, number];

const bg: Rgba = [14, 12, 10, 255];
const shell: Rgba = [34, 28, 20, 255];
const shellLine: Rgba = [58, 47, 34, 255];
const brass: Rgba = [224, 169, 74, 255];
const dark: Rgba = [14, 12, 10, 255];

// Coordonnées dans une grille de 32 unités, comme l'icône Windows.
function roundedRect(x: number, y: number, x0: number, y0: number, x1: number, y1: number, r: number) {
  if (x < x0 || x > x1 || y < y0 || y > y1) return false;
  const cx = Math.min(Math.max(x, x0 + r), x1 - r);
  const cy = Math.min(Math.max(y, y0 + r), y1 - r);
  const dx = x - cx;
  const dy = y - cy;
  return dx * dx + dy * dy <= r * r;
}

function circle(x: number, y: number, cx: number, cy: number, r: number) {
  const dx = x - cx;
  const dy = y - cy;
  return dx * dx + dy * dy <= r * r;
}

function sample(x: number, y: number): Rgba {
  // Châssis de la cassette.
  if (roundedRect(x, y, 3.5, 7.5, 28.5, 24.5, 1.6)) {
    const edge = !roundedRect(x, y, 4.1, 8.1, 27.9, 23.9, 1.2);
    if (edge) return shellLine;
    // Bobines, puis fenêtre centrale autour.
    if (circle(x, y, 11.9, 15.6, 3.4) || circle(x, y, 20.1, 15.6, 3.4)) {
      if (circle(x, y, 11.9, 15.6, 1.1) || circle(x, y, 20.1, 15.6, 1.1)) return dark;
      return brass;
    }
    if (roundedRect(x, y, 7.2, 10.4, 24.8, 21, 1)) return dark;
    return shell;
  }
  return bg;
}

function render(size: number, supersample = 3): Uint8Array {
  const rgba = new Uint8Array(size * size * 4);
  const step = 1 / supersample;
  for (let py = 0; py < size; py++) {
    for (let px = 0; px < size; px++) {
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (let sy = 0; sy < supersample; sy++) {
        for (let sx = 0; sx < supersample; sx++) {
          const ux = ((px + (sx + 0.5) * step) / size) * 32;
          const uy = ((py + (sy + 0.5) * step) / size) * 32;
          const [cr, cg, cb, ca] = sample(ux, uy);
          r += cr;
          g += cg;
          b += cb;
          a += ca;
        }
      }
      const count = supersample * supersample;
      const offset = (py * size + px) * 4;
      rgba[offset] = Math.round(r / count);
      rgba[offset + 1] = Math.round(g / count);
      rgba[offset + 2] = Math.round(b / count);
      rgba[offset + 3] = Math.round(a / count);
    }
  }
  return rgba;
}

const crcTable = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Uint8Array): number {
  let c = 0xffffffff;
  for (const byte of bytes) c = crcTable[(c ^ byte) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type: string, data: Uint8Array): Buffer {
  const body = Buffer.concat([Buffer.from(type, "ascii"), Buffer.from(data)]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), body.length + 4);
  return out;
}

function png(size: number): Buffer {
  const rgba = render(size);
  const raw = Buffer.alloc(size * (size * 4 + 1));
  for (let y = 0; y < size; y++) {
    raw[y * (size * 4 + 1)] = 0;
    Buffer.from(rgba.buffer, y * size * 4, size * 4).copy(raw, y * (size * 4 + 1) + 1);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr.writeUInt8(8, 8);
  ihdr.writeUInt8(6, 9);
  ihdr.writeUInt8(0, 10);
  ihdr.writeUInt8(0, 11);
  ihdr.writeUInt8(0, 12);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", new Uint8Array()),
  ]);
}

const dir = join(import.meta.dir, "..", "crates", "web", "icons");
await mkdir(dir, { recursive: true });
for (const size of [192, 512]) {
  const file = join(dir, `icon-${size}.png`);
  const data = png(size);
  await Bun.write(file, data);
  console.log("écrit", file, data.length, "octets");
}
