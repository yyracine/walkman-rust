// Génère trois courtes pistes WAV de test dans sample-music/.
// Utilisé uniquement pour vérifier le scan, le streaming et la lecture.

import { mkdir } from "node:fs/promises";
import { join } from "node:path";

const SR = 44100;

function wav(samples: Float32Array): Buffer {
  const data = Buffer.alloc(samples.length * 2);
  for (let i = 0; i < samples.length; i++) {
    const value = Math.max(-1, Math.min(1, samples[i]));
    data.writeInt16LE(Math.round(value * 32767), i * 2);
  }
  const header = Buffer.alloc(44);
  header.write("RIFF", 0);
  header.writeUInt32LE(36 + data.length, 4);
  header.write("WAVE", 8);
  header.write("fmt ", 12);
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20);
  header.writeUInt16LE(1, 22);
  header.writeUInt32LE(SR, 24);
  header.writeUInt32LE(SR * 2, 28);
  header.writeUInt16LE(2, 32);
  header.writeUInt16LE(16, 34);
  header.write("data", 36);
  header.writeUInt32LE(data.length, 40);
  return Buffer.concat([header, data]);
}

type Tone = { freq: number; gain: number; beat?: number };

function render(seconds: number, tones: Tone[]): Float32Array {
  const total = Math.floor(seconds * SR);
  const out = new Float32Array(total);
  for (let i = 0; i < total; i++) {
    const t = i / SR;
    let sample = 0;
    for (const tone of tones) {
      const wobble = tone.beat ? 0.55 + 0.45 * Math.sin(2 * Math.PI * tone.beat * t) : 1;
      sample += Math.sin(2 * Math.PI * tone.freq * t) * tone.gain * wobble;
    }
    // fade in / fade out pour éviter les clics
    const fade = Math.min(1, t / 0.35, (seconds - t) / 0.6);
    out[i] = sample * Math.max(0, fade) * 0.42;
  }
  return out;
}

const tracks: Array<{ dir: string; file: string; seconds: number; tones: Tone[] }> = [
  {
    dir: "Neon Coast",
    file: "01 - Night Drive.wav",
    seconds: 9,
    tones: [
      { freq: 110, gain: 0.5 },
      { freq: 164.81, gain: 0.34 },
      { freq: 220, gain: 0.22, beat: 0.5 },
    ],
  },
  {
    dir: "Neon Coast",
    file: "02 - Cassette Sunrise.wav",
    seconds: 8,
    tones: [
      { freq: 146.83, gain: 0.45 },
      { freq: 220, gain: 0.3 },
      { freq: 293.66, gain: 0.2, beat: 0.33 },
    ],
  },
  {
    dir: "Tape Echoes",
    file: "01 - Reel to Reel.wav",
    seconds: 10,
    tones: [
      { freq: 98, gain: 0.5 },
      { freq: 146.83, gain: 0.28 },
      { freq: 196, gain: 0.18, beat: 0.25 },
    ],
  },
];

const root = join(import.meta.dir, "..", "sample-music");
for (const track of tracks) {
  const dir = join(root, track.dir);
  await mkdir(dir, { recursive: true });
  const file = join(dir, track.file);
  await Bun.write(file, wav(render(track.seconds, track.tones)));
  console.log("écrit", file);
}
console.log("sample-music prêt :", tracks.length, "pistes");
