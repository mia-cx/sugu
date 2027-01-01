/** Draw the floor with one character per tile. */

import type { Size } from "./room.ts";

const WHOLE = "#";
const STRAIGHT = "+";

export function draw(columns: number[], rows: number[], tile: Size): string[] {
  const character = (width: number, depth: number) =>
    width === tile[0] && depth === tile[1] ? WHOLE : STRAIGHT;
  return rows.map((depth) => columns.map((width) => character(width, depth)).join(""));
}
