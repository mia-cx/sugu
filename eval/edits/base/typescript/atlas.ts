import { Pixels, type Size } from "./pixels.ts";

/** Where one tile ended up on a sheet. */
export interface Region {
  readonly tag: string;
  readonly x: number;
  readonly y: number;
  readonly size: Size;
}

const CLEAR = [0, 0, 0, 0] as const;

/** A sheet that is being filled, from left to right in shelves. `seal` finishes it. */
export class Atlas {
  readonly #image: Pixels;
  readonly #regions: Region[] = [];
  readonly #gap: number;
  #x = 0;
  #y = 0;
  #shelf = 0;

  /** Starts an empty, transparent sheet. `gap` is the space kept between neighbouring tiles. */
  constructor(size: Size, gap = 1) {
    this.#image = new Pixels(size, CLEAR);
    this.#gap = gap;
  }

  /**
   * Copies a tile to the next free spot, on a new shelf when the current one is full.
   * Returns false and changes nothing when the tile does not fit.
   */
  place(tile: Pixels, tag: string): boolean {
    const { size } = tile;
    const sheet = this.#image.size;
    const wraps = this.#x + size.width > sheet.width;
    const x = wraps ? 0 : this.#x;
    const y = wraps ? this.#y + this.#shelf + this.#gap : this.#y;
    if (size.width > sheet.width || y + size.height > sheet.height) return false;
    this.#image.paste(tile, x, y);
    this.#regions.push({ tag, x, y, size });
    this.#x = x + size.width + this.#gap;
    this.#y = y;
    this.#shelf = Math.max(wraps ? 0 : this.#shelf, size.height);
    return true;
  }

  /** Finishes the sheet and cuts off the unused rows at the bottom. */
  seal(): Sheet {
    const height = Math.max(this.#y + this.#shelf, 1);
    const image = new Pixels({ width: this.#image.size.width, height }, CLEAR);
    image.paste(this.#image, 0, 0);
    return new Sheet(image, this.#regions);
  }
}

/** A finished sheet. */
export class Sheet {
  readonly image: Pixels;
  readonly #regions: readonly Region[];

  constructor(image: Pixels, regions: readonly Region[]) {
    this.image = image;
    this.#regions = regions;
  }

  /** Calls `visit` with every region, in the order the tiles were placed. */
  eachRegion(visit: (region: Region) => void): void {
    this.#regions.forEach((region) => visit(region));
  }
}
