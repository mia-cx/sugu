/** A flat sheet with printable front and back faces. */

export type Side = "T" | "B";
export type Position = [x: number, y: number];

export interface Surface {
  stamp: number | null;
  marks: string[];
}

export interface Layer {
  top: Surface;
  bottom: Surface;
}

function blank(): Surface {
  return { stamp: null, marks: [] };
}

function key([x, y]: Position): string {
  return `${x},${y}`;
}

export class Sheet {
  readonly width: number;
  readonly height: number;
  readonly cells = new Map<string, Layer>();

  constructor(width: number, height: number) {
    this.width = width;
    this.height = height;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        this.cells.set(key([x, y]), { top: blank(), bottom: blank() });
      }
    }
  }

  /** Look directly through holes. Off-sheet positions are empty too. */
  exposed(side: Side, position: Position): Surface | undefined {
    const cell = this.cells.get(key(position));
    return side === "T" ? cell?.top : cell?.bottom;
  }

  /** Cut holes in the sheet. */
  punch(positions: Iterable<Position>): void {
    for (const position of positions) {
      this.cells.delete(key(position));
    }
  }
}
