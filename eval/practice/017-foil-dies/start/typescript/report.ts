/** Proof both faces and reconcile the foil spent on every impression. */

import type { Position, Sheet, Side } from "./paper.ts";

export type Mark = [name: string, side: Side, x: number, y: number];

export interface Ticket {
  top: string[];
  bottom: string[];
  marks: Mark[];
  waste: [number: number, lost: number][];
  thickest: [layers: number, count: number];
}

interface Impression {
  colour: string;
  spent: number;
}

export class Press {
  readonly sheet: Sheet;
  readonly impressions = new Map<number, Impression>();
  readonly marks: string[] = [];

  constructor(sheet: Sheet) {
    this.sheet = sheet;
  }

  /** Multiple registration marks may share a point. */
  register(name: string, side: Side, position: Position): string | null {
    if (this.marks.includes(name)) return "duplicate";
    const face = this.sheet.exposed(side, position);
    if (!face) return "outside";
    face.marks.push(name);
    this.marks.push(name);
    return null;
  }

  /** Spend foil even where the die misses the paper. */
  stamp(number: number, colour: string, side: Side, positions: Iterable<Position>): void {
    const ink: Impression = { colour, spent: 0 };
    this.impressions.set(number, ink);
    for (const position of positions) {
      ink.spent += 1;
      const face = this.sheet.exposed(side, position);
      if (face) face.stamp = number;
    }
  }

  /** Read both faces without changing the state of the press. */
  proof(): Ticket {
    return new Proof(this).render();
  }
}

class Proof {
  private readonly press: Press;
  private readonly sheet: Sheet;
  private readonly visible = new Map<string, Mark>();
  private readonly counts = new Map<number, number>();

  constructor(press: Press) {
    this.press = press;
    this.sheet = press.sheet;
  }

  private pixel(side: Side, x: number, y: number): string {
    const face = this.sheet.exposed(side, [x, y]);
    if (!face) return "-";
    if (face.stamp !== null) {
      this.counts.set(face.stamp, (this.counts.get(face.stamp) ?? 0) + 1);
      return this.press.impressions.get(face.stamp)!.colour;
    }
    for (const name of face.marks) {
      this.visible.set(name, [name, side, x, y]);
    }
    return ".";
  }

  private image(side: Side): string[] {
    const rows: string[] = [];
    for (let y = 0; y < this.sheet.height; y++) {
      let row = "";
      for (let x = 0; x < this.sheet.width; x++) {
        row += this.pixel(side, x, y);
      }
      rows.push(row);
    }
    return rows;
  }

  /** Maximum stack depth, and the number of grid positions at that depth. */
  private thickness(): Ticket["thickest"] {
    const count = this.sheet.cells.size;
    return [count ? 1 : 0, count];
  }

  /** Count hidden and discarded foil with the original pass number. */
  private losses(): Ticket["waste"] {
    return [...this.press.impressions].map(([number, ink]) => [
      number,
      ink.spent - (this.counts.get(number) ?? 0),
    ]);
  }

  private register(): Mark[] {
    return this.press.marks.flatMap((name) => {
      const mark = this.visible.get(name);
      return mark ? [mark] : [];
    });
  }

  render(): Ticket {
    const top = this.image("T");
    const bottom = this.image("B");
    return {
      top,
      bottom,
      marks: this.register(),
      waste: this.losses(),
      thickest: this.thickness(),
    };
  }
}
