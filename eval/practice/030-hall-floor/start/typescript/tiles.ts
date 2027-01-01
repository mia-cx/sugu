/** Divide the floor into tiles and sort the pieces for the saw. */

import type { Size } from "./room.ts";

export interface Pieces {
  whole: number;
  straight: [width: number, depth: number, count: number][];
}

/** Return the widths of the columns, or the depths of the rows, from wall to wall. */
export function strips(length: number, tile: number, start: number): number[] {
  const sizes: number[] = [];
  let begin = 0;
  for (let line = start || tile; line < length; line += tile) {
    sizes.push(line - begin);
    begin = line;
  }
  return [...sizes, length - begin];
}

/** Count equal strips, smallest first. */
function tally(strips: number[]): [size: number, count: number][] {
  const counts = new Map<number, number>();
  for (const size of strips) counts.set(size, (counts.get(size) ?? 0) + 1);
  return [...counts].sort(([a], [b]) => a - b);
}

/** Every row has the same columns, so equal strips can be multiplied. */
export function countPieces(columns: number[], rows: number[], tile: Size): Pieces {
  const pieces: Pieces = { whole: 0, straight: [] };
  const depths = tally(rows);
  for (const [width, across] of tally(columns)) {
    for (const [depth, down] of depths) {
      if (width === tile[0] && depth === tile[1]) pieces.whole = across * down;
      else pieces.straight.push([width, depth, across * down]);
    }
  }
  return pieces;
}
