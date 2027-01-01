/** Skirting board: the runs along the walls and the sticks to cut them from. */

import { type Door, type Size, type Wall, wallLength } from "./room.ts";

type Gap = [from: number, to: number];

/** Return the lengths that are left of a wall between its gaps. */
function without(length: number, gaps: Gap[]): number[] {
  const runs: number[] = [];
  let position = 0;
  for (const [from, to] of gaps.toSorted(([a], [b]) => a - b)) {
    if (from > position) runs.push(from - position);
    position = Math.max(position, to);
  }
  if (length > position) runs.push(length - position);
  return runs;
}

/** Return the runs along each wall, which a door interrupts. */
export function wallRuns(room: Size, doors: Door[]): Record<Wall, number[]> {
  const along = (wall: Wall) => {
    const gaps = doors.filter(([side]) => side === wall).map(([, from, to]): Gap => [from, to]);
    return without(wallLength(room, wall), gaps);
  };
  return {
    north: along("north"),
    east: along("east"),
    south: along("south"),
    west: along("west"),
  };
}

/** Cut full sticks first, then fit the rests, longest first, into the first stick with room. */
export function countSticks(runs: number[], stick: number): number {
  let full = 0;
  for (const run of runs) full += Math.floor(run / stick);
  const rests = runs.map((run) => run % stick).filter((rest) => rest > 0);

  const spare: number[] = [];
  for (const rest of rests.sort((a, b) => b - a)) {
    const index = spare.findIndex((left) => left >= rest);
    if (index === -1) spare.push(stick - rest);
    else spare[index] -= rest;
  }
  return full + spare.length;
}
