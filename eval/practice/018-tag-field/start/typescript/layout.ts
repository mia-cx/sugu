/** Rows on the screen, and which place in the message is where. */

import { type Cell, show, width } from "./cells.ts";

export class Layout {
  private readonly cells: Cell[];
  /** The index of the first cell of each row. */
  readonly starts: number[] = [0];

  constructor(cells: Cell[], columns: number) {
    this.cells = cells;
    let used = 0;
    let afterSpace: number | null = null;
    for (const [index, cell] of cells.entries()) {
      if (cell === "\n") {
        this.starts.push(index + 1);
        used = 0;
        afterSpace = null;
        continue;
      }
      if (cell === " ") {
        afterSpace = index + 1;
      } else if (used + width(cell) > columns && index > this.starts.at(-1)!) {
        let start = afterSpace ?? index;
        if (this.columns(start, index) + width(cell) > columns) {
          if (start < index) this.starts.push(start);
          start = index;
        }
        this.starts.push(start);
        used = this.columns(start, index);
        afterSpace = null;
      }
      used += width(cell);
    }
  }

  private columns(start: number, end: number): number {
    return this.cells.slice(start, end).reduce((sum, cell) => sum + width(cell), 0);
  }

  /** The last place that belongs to a row. The one after its last cell is in the next row. */
  lastPlace(row: number): number {
    return row + 1 < this.starts.length ? this.starts[row + 1] - 1 : this.cells.length;
  }

  /** The row and column of a place in the message. */
  where(place: number): [row: number, column: number] {
    const row = this.starts.findLastIndex((start) => start <= place);
    return [row, this.columns(this.starts[row], place)];
  }

  /** The place nearest to a column of a row. */
  placeAt(row: number, column: number): number {
    row = Math.min(Math.max(row, 0), this.starts.length - 1);
    for (let place = this.starts[row]; place < this.lastPlace(row); place++) {
      const size = width(this.cells[place]);
      if (2 * column < size || column < 1) return place;
      column -= size;
    }
    return this.lastPlace(row);
  }

  rows(): string[] {
    return this.starts.map((start, row) =>
      this.cells
        .slice(start, this.starts[row + 1])
        .map(show)
        .join("")
        .replace(/\n$/, ""),
    );
  }
}
