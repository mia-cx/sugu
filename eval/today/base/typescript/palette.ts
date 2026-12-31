export interface Color {
  readonly red: number;
  readonly green: number;
  readonly blue: number;
}

export class Palette {
  readonly name: string;
  readonly colors: Color[];

  constructor(name: string, colors: Color[] = []) {
    this.name = name;
    this.colors = colors;
  }

  /** The palette new documents start with: black and white. */
  static standard(): Palette {
    return new Palette("Black and white", [
      { red: 0, green: 0, blue: 0 },
      { red: 255, green: 255, blue: 255 },
    ]);
  }

  /** Adds a colour unless the palette already has it. Returns whether it was added. */
  add(color: Color): boolean {
    if (this.#indexOf(color) >= 0) return false;
    this.colors.push(color);
    return true;
  }

  /** Removes a colour and keeps the others in order. Returns whether it was there. */
  remove(color: Color): boolean {
    const found = this.#indexOf(color);
    if (found >= 0) this.colors.splice(found, 1);
    return found >= 0;
  }

  /** The index of the closest colour as the eye sees it, or -1 for an empty palette. Ties go to the first. */
  nearest(color: Color): number {
    let best = -1;
    let shortest = Infinity;
    this.colors.forEach((other, at) => {
      const distance = distanceBetween(other, color);
      if (distance < shortest) {
        best = at;
        shortest = distance;
      }
    });
    return best;
  }

  /** Orders the colours from dark to light. */
  sortByLightness(): void {
    this.colors.sort((a, b) => lightness(a) - lightness(b));
  }

  #indexOf(color: Color): number {
    return this.colors.findIndex((c) => distanceBetween(c, color) === 0);
  }
}

// Red and blue count for less than green, and shift with how red the pair is.
function distanceBetween(a: Color, b: Color): number {
  const mean = Math.trunc((a.red + b.red) / 2);
  const red = a.red - b.red;
  const green = a.green - b.green;
  const blue = a.blue - b.blue;
  const weightedRed = Math.trunc(((512 + mean) * red * red) / 256);
  const weightedBlue = Math.trunc(((767 - mean) * blue * blue) / 256);
  return weightedRed + 4 * green * green + weightedBlue;
}

function lightness(color: Color): number {
  return 299 * color.red + 587 * color.green + 114 * color.blue;
}
