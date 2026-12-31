/** The message field: what the keys and the mouse do. */

import { type Cell, split } from "./cells.ts";
import { Layout } from "./layout.ts";
import * as markup from "./markup.ts";

export interface Look {
  rows: string[];
  caret: [row: number, column: number];
  selected: string;
}

export class Field {
  private readonly columns: number;
  private cells: Cell[];
  private caret: number;
  private anchor: number;
  /** The column that up and down try to keep. */
  goal: number | null = null;

  constructor(columns: number, text: string) {
    this.columns = columns;
    this.cells = markup.read(text);
    this.caret = this.anchor = this.cells.length;
  }

  private layout(): Layout {
    return new Layout(this.cells, this.columns);
  }

  private selection(): [start: number, end: number] {
    return [Math.min(this.anchor, this.caret), Math.max(this.anchor, this.caret)];
  }

  // Changing the message

  /** Put cells in place of others, with the caret behind them. */
  private replace(start: number, end: number, cells: Cell[]): void {
    this.cells = [...this.cells.slice(0, start), ...cells, ...this.cells.slice(end)];
    this.caret = this.anchor = start + cells.length;
  }

  type(text: string): void {
    this.replace(...this.selection(), split(text));
  }

  paste(text: string): void {
    this.replace(...this.selection(), markup.read(text));
  }

  mention(id: string, name: string): void {
    this.replace(...this.selection(), [{ id, name }]);
  }

  back(): void {
    const [start, end] = this.selection();
    this.replace(start === end ? Math.max(start - 1, 0) : start, end, []);
  }

  delete(): void {
    const [start, end] = this.selection();
    this.replace(start, start === end ? end + 1 : end, []);
  }

  copy(): string {
    return markup.write(this.cells.slice(...this.selection()));
  }

  cut(): string {
    const copied = this.copy();
    this.replace(...this.selection(), []);
    return copied;
  }

  send(): string {
    const sent = markup.write(this.cells);
    this.replace(0, this.cells.length, []);
    return sent;
  }

  // Moving about

  private go(place: number, extend: boolean): void {
    this.caret = place;
    if (!extend) this.anchor = place;
  }

  left(extend: boolean): void {
    const [start, end] = this.selection();
    if (start < end && !extend) {
      this.go(start, extend);
    } else {
      this.go(Math.max(this.caret - 1, 0), extend);
    }
  }

  right(extend: boolean): void {
    const [start, end] = this.selection();
    if (start < end && !extend) {
      this.go(end, extend);
    } else {
      this.go(Math.min(this.caret + 1, this.cells.length), extend);
    }
  }

  home(extend: boolean): void {
    const layout = this.layout();
    const [row] = layout.where(this.caret);
    this.go(layout.starts[row], extend);
  }

  end(extend: boolean): void {
    const layout = this.layout();
    const [row] = layout.where(this.caret);
    this.go(layout.lastPlace(row), extend);
  }

  up(extend: boolean): void {
    this.climb(-1, extend);
  }

  down(extend: boolean): void {
    this.climb(1, extend);
  }

  private climb(by: number, extend: boolean): void {
    const layout = this.layout();
    const [row, column] = layout.where(this.caret);
    this.goal ??= column;
    if (row + by >= 0 && row + by < layout.starts.length) {
      this.go(layout.placeAt(row + by, this.goal), extend);
    } else {
      this.go(this.caret, extend);
    }
  }

  click(row: number, column: number, extend: boolean): void {
    this.go(this.layout().placeAt(row - 1, column), extend);
  }

  all(): void {
    this.anchor = 0;
    this.caret = this.cells.length;
  }

  look(): Look {
    const layout = this.layout();
    const [row, column] = layout.where(this.caret);
    return { rows: layout.rows(), caret: [row + 1, column], selected: this.copy() };
  }
}
