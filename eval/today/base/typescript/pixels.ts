/** Width and height in pixels. */
export interface Size {
  readonly width: number;
  readonly height: number;
}

/** An image as rows of RGBA values from 0 to 255. */
export class Pixels {
  readonly size: Size;
  // Four entries per pixel, row by row.
  readonly #channels: number[];

  /** A new image with every pixel set to one RGBA colour. */
  constructor(size: Size, color: readonly [number, number, number, number] = [0, 0, 0, 255]) {
    this.size = size;
    this.#channels = [];
    const levels = color.map((c) => within(c, 256));
    for (let left = size.width * size.height; left > 0; left--) {
      this.#channels.push(...levels);
    }
  }

  /** A separate copy. */
  duplicate(): Pixels {
    const copy = new Pixels(this.size);
    copy.paste(this, 0, 0);
    return copy;
  }

  /** One channel of one pixel: 0 red, 1 green, 2 blue, 3 alpha. Outside the image it reads the nearest edge. */
  read(x: number, y: number, channel: number): number {
    const column = within(x, this.size.width);
    const row = within(y, this.size.height);
    return this.#channels[this.#offset(column, row) + channel]!;
  }

  /** Sets one channel, clamped to 0 to 255. Outside the image it does nothing. */
  write(x: number, y: number, channel: number, value: number): void {
    if (this.#contains(x, y)) {
      this.#channels[this.#offset(x, y) + channel] = within(value, 256);
    }
  }

  /** Reverses red, green and blue. Alpha stays. */
  invert(): void {
    this.#channels.forEach((value, at) => {
      if (at % 4 !== 3) this.#channels[at] = 255 - value;
    });
  }

  /** Copies `source` into this image with its top left corner at `x`, `y`. Parts outside are dropped. */
  paste(source: Pixels, x: number, y: number): void {
    for (let row = 0; row < source.size.height; row++) {
      for (let column = 0; column < source.size.width; column++) {
        for (let channel = 0; channel < 4; channel++) {
          this.write(x + column, y + row, channel, source.read(column, row, channel));
        }
      }
    }
  }

  /** How many pixels have each value from 0 to 255 in one channel. */
  histogram(channel: number): number[] {
    const counts = new Array<number>(256).fill(0);
    for (let at = channel; at < this.#channels.length; at += 4) {
      counts[this.#channels[at]!]!++;
    }
    return counts;
  }

  #contains(x: number, y: number): boolean {
    return x >= 0 && y >= 0 && x < this.size.width && y < this.size.height;
  }

  #offset(x: number, y: number): number {
    return (y * this.size.width + x) * 4;
  }
}

function within(value: number, limit: number): number {
  return Math.min(Math.max(value, 0), limit - 1);
}
