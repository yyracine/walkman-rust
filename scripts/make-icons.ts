// Génère l'icône Windows (ICO 32x32, cassette sombre) requise par tauri-build.

import { mkdir } from "node:fs/promises";
import { join } from "node:path";

const SIZE = 32;

type Rgba = [number, number, number, number];

const bg: Rgba = [14, 12, 10, 255];
const shell: Rgba = [34, 28, 20, 255];
const shellLine: Rgba = [58, 47, 34, 255];
const brass: Rgba = [224, 169, 74, 255];
const dark: Rgba = [14, 12, 10, 255];

function inCircle(x: number, y: number, cx: number, cy: number, r: number): boolean {
  const dx = x + 0.5 - cx;
  const dy = y + 0.5 - cy;
  return dx * dx + dy * dy <= r * r;
}

function pixel(x: number, y: number): Rgba {
  // châssis
  if (x >= 2 && x <= 29 && y >= 7 && y <= 24) {
    if (x === 2 || x === 29 || y === 7 || y === 24) return shellLine;
    if (y === 8 || y === 23) return shellLine;
    // fenêtre de la cassette
    if (x >= 8 && x <= 23 && y >= 11 && y <= 20) {
      if (inCircle(x, y, 11.5, 15.5, 4.2) || inCircle(x, y, 20.5, 15.5, 4.2)) {
        if (inCircle(x, y, 11.5, 15.5, 1.3) || inCircle(x, y, 20.5, 15.5, 1.3)) return dark;
        return brass;
      }
      if (x >= 14 && x <= 17 && y >= 12 && y <= 19) return dark;
      return dark;
    }
    return shell;
  }
  return bg;
}

const rgba = new Uint8Array(SIZE * SIZE * 4);
for (let y = 0; y < SIZE; y++) {
  for (let x = 0; x < SIZE; x++) {
    const [r, g, b, a] = pixel(x, y);
    const offset = (y * SIZE + x) * 4;
    rgba[offset] = r;
    rgba[offset + 1] = g;
    rgba[offset + 2] = b;
    rgba[offset + 3] = a;
  }
}

// DIB 32 bits, lignes du bas vers le haut, BGRA
const xor = Buffer.alloc(SIZE * SIZE * 4);
for (let y = 0; y < SIZE; y++) {
  for (let x = 0; x < SIZE; x++) {
    const src = ((SIZE - 1 - y) * SIZE + x) * 4;
    const dst = (y * SIZE + x) * 4;
    xor[dst] = rgba[src + 2];
    xor[dst + 1] = rgba[src + 1];
    xor[dst + 2] = rgba[src];
    xor[dst + 3] = rgba[src + 3];
  }
}

const header = Buffer.alloc(40);
header.writeUInt32LE(40, 0);
header.writeInt32LE(SIZE, 4);
header.writeInt32LE(SIZE * 2, 8);
header.writeUInt16LE(1, 12);
header.writeUInt16LE(32, 14);
header.writeUInt32LE(0, 16);
header.writeUInt32LE(xor.length, 20);

const mask = Buffer.alloc((SIZE / 8) * SIZE);
const image = Buffer.concat([header, xor, mask]);

const entry = Buffer.alloc(16);
entry.writeUInt8(SIZE, 0);
entry.writeUInt8(SIZE, 1);
entry.writeUInt16LE(1, 4);
entry.writeUInt16LE(32, 6);
entry.writeUInt32LE(image.length, 8);
entry.writeUInt32LE(22, 12);

const dir = Buffer.alloc(6);
dir.writeUInt16LE(0, 0);
dir.writeUInt16LE(1, 2);
dir.writeUInt16LE(1, 4);

const icons = join(import.meta.dir, "..", "src-tauri", "icons");
await mkdir(icons, { recursive: true });
const file = join(icons, "icon.ico");
await Bun.write(file, Buffer.concat([dir, entry, image]));
console.log("écrit", file, image.length + 22, "octets");
