// dither.c in plain JavaScript, for engines that load source: dither.mjs MODE HEIGHT
const WIDTH = 4096;
const mode = Number(process.argv[2] ?? 2);
const height = Number(process.argv[3] ?? 4096);
const image = new Uint8Array(WIDTH * height * 4);
const palette = new Int32Array(16 * 3);

let noise = 1;
for (let y = 0; y < height; y++)
  for (let x = 0; x < WIDTH; x++) {
    const p = (y * WIDTH + x) * 4;
    noise = (Math.imul(noise, 1664525) + 1013904223) | 0;
    image[p] = x >> 4;
    image[p + 1] = y >> 4;
    image[p + 2] = ((x + y) >> 5) ^ (noise >>> 28);
    image[p + 3] = 255;
  }
for (let i = 0; i < 16; i++)
  for (let c = 0; c < 3; c++) palette[i * 3 + c] = (i >> c) & 1 ? 255 : i & 8 ? 96 : 0;

function dither() {
  let here = new Int32Array((WIDTH + 2) * 3);
  let below = new Int32Array((WIDTH + 2) * 3);
  const want = new Int32Array(3);
  for (let y = 0; y < height; y++) {
    below.fill(0);
    for (let x = 0; x < WIDTH; x++) {
      const p = (y * WIDTH + x) * 4;
      for (let c = 0; c < 3; c++) {
        const v = image[p + c] + (here[(x + 1) * 3 + c] >> 4);
        want[c] = v < 0 ? 0 : v > 255 ? 255 : v;
      }
      let pick = 0;
      if (mode === 16) {
        let best = 0x7fffffff;
        for (let i = 0; i < 16; i++) {
          const r = want[0] - palette[i * 3];
          const g = want[1] - palette[i * 3 + 1];
          const b = want[2] - palette[i * 3 + 2];
          const distance = r * r + g * g + b * b;
          if (distance < best) { best = distance; pick = i; }
        }
      }
      for (let c = 0; c < 3; c++) {
        const got = mode === 16 ? palette[pick * 3 + c] : want[c] < 128 ? 0 : 255;
        const e = want[c] - got;
        image[p + c] = got;
        here[(x + 2) * 3 + c] += e * 7;
        below[x * 3 + c] += e * 3;
        below[(x + 1) * 3 + c] += e * 5;
        below[(x + 2) * 3 + c] += e;
      }
    }
    [here, below] = [below, here];
  }
}

const start = performance.now();
dither();
const ms = performance.now() - start;
let hash = 2166136261;
for (const byte of image) hash = Math.imul(hash ^ byte, 16777619);
console.log(mode, height, ms.toFixed(1), (hash >>> 0).toString(16).padStart(8, "0"));
