import type { Color, Palette } from "./palette.ts";
import type { Pixels } from "./pixels.ts";

/** How `diffuse` spreads rounding errors. */
export interface Diffusion {
  /** Percent of each error passed on. Lower values give flatter areas and less noise. 100 by default. */
  readonly strength?: number;
  /** Alternates the direction of rows, which hides diagonal streaks. On by default. */
  readonly serpentine?: boolean;
}

const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/**
 * Replaces every pixel by a palette colour with Floyd-Steinberg error diffusion.
 * Alpha stays. An empty palette changes nothing. Returns how many pixels changed.
 */
export function diffuse(image: Pixels, colors: Palette, options: Diffusion = {}): number {
  const { strength = 100, serpentine = true } = options;
  if (colors.colors.length === 0) return 0;
  const { width, height } = image.size;
  let changed = 0;
  for (let y = 0; y < height; y++) {
    const backwards = serpentine && y % 2 === 1;
    for (let step = 0; step < width; step++) {
      const x = backwards ? width - 1 - step : step;
      if (settle(image, colors, x, y, strength, backwards ? -1 : 1)) changed++;
    }
  }
  return changed;
}

/**
 * Replaces every pixel by a palette colour with a repeating 4 by 4 pattern.
 * Unlike `diffuse`, each pixel depends only on itself, so tiles match at their edges.
 * `spread` is how far the pattern may push a channel, from 0 to 255.
 */
export function ordered(image: Pixels, colors: Palette, spread = 64): void {
  if (colors.colors.length === 0) return;
  const { width, height } = image.size;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const push = Math.trunc(((BAYER[(y % 4) * 4 + (x % 4)]! * 2 - 15) * spread) / 32);
      const { red, green, blue } = colorAt(image, x, y);
      const wanted = { red: red + push, green: green + push, blue: blue + push };
      put(image, x, y, colors.colors[colors.nearest(wanted)]!);
    }
  }
}

function settle(image: Pixels, colors: Palette, x: number, y: number, strength: number, ahead: number): boolean {
  const wanted = colorAt(image, x, y);
  const chosen = colors.colors[colors.nearest(wanted)]!;
  const errors = [wanted.red - chosen.red, wanted.green - chosen.green, wanted.blue - chosen.blue];
  put(image, x, y, chosen);
  let changed = false;
  errors.forEach((full, channel) => {
    const error = Math.trunc((full * strength) / 100);
    if (error !== 0) {
      changed = true;
      nudge(image, x + ahead, y, channel, Math.trunc((error * 7) / 16));
      nudge(image, x - ahead, y + 1, channel, Math.trunc((error * 3) / 16));
      nudge(image, x, y + 1, channel, Math.trunc((error * 5) / 16));
      nudge(image, x + ahead, y + 1, channel, Math.trunc(error / 16));
    }
  });
  return changed;
}

function nudge(image: Pixels, x: number, y: number, channel: number, amount: number): void {
  image.write(x, y, channel, image.read(x, y, channel) + amount);
}

function colorAt(image: Pixels, x: number, y: number): Color {
  return { red: image.read(x, y, 0), green: image.read(x, y, 1), blue: image.read(x, y, 2) };
}

function put(image: Pixels, x: number, y: number, color: Color): void {
  image.write(x, y, 0, color.red);
  image.write(x, y, 1, color.green);
  image.write(x, y, 2, color.blue);
}
