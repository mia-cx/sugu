/** Plan stencilled walls. */

import { readFileSync } from "node:fs";

type Place = [row: number, column: number];

interface Stencil {
  sheet: string[];
  pin: Place;
}

interface Stamp {
  stencil: string;
  at: Place;
  back: boolean;
  turns: number;
  paint: string;
}

interface Plan {
  wall: string[];
  stencils: Record<string, Stencil>;
  stamps: Stamp[];
}

function turnBack(sheet: string[], [row, column]: Place): [sheet: string[], pin: Place] {
  return [
    sheet.map((line) => [...line].reverse().join("")),
    [row, sheet[0].length - 1 - column],
  ];
}

/** Turn clockwise. The bottom row becomes the left column. */
function turn(sheet: string[], pin: Place, turns: number): [sheet: string[], pin: Place] {
  let [row, column] = pin;
  const height = sheet.length;
  for (let turned = 0; turned < turns; turned++) {
    const lines = sheet.toReversed();
    sheet = [...lines[0]].map((_, at) => lines.map((line) => line[at]).join(""));
    [row, column] = [column, height - 1 - row];
  }
  return [sheet, [row, column]];
}

/** The wall squares that this stamp paints, counted from 0. */
function holes(stencil: Stencil, stamp: Stamp): Place[] {
  let sheet = stencil.sheet;
  let pin: Place = [stencil.pin[0] - 1, stencil.pin[1] - 1];
  if (stamp.back) [sheet, pin] = turnBack(sheet, pin);
  [sheet, pin] = turn(sheet, pin, stamp.turns);
  const top = stamp.at[0] - 1 - pin[0];
  const left = stamp.at[1] - 1 - pin[1];
  const squares: Place[] = [];
  for (const [row, line] of sheet.entries()) {
    for (const [column, spot] of [...line].entries()) {
      if (spot === "#") squares.push([top + row, left + column]);
    }
  }
  return squares;
}

function solve(plan: Plan): { wall: string[]; refused: number[] } {
  const wall = plan.wall.map((row) => [...row]);
  const refused: number[] = [];
  for (const [index, stamp] of plan.stamps.entries()) {
    const squares = holes(plan.stencils[stamp.stencil], stamp);
    if (squares.some(([r, c]) => r < 0 || r >= wall.length || c < 0 || c >= wall[0].length)) {
      refused.push(index + 1);
      continue;
    }
    for (const [row, column] of squares) wall[row][column] = stamp.paint;
  }
  return { wall: wall.map((row) => row.join("")), refused };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
