/** Plan the tiles and the skirting for the floor of a hall. */

import { readFileSync } from "node:fs";
import { type Door, type Problem, problems, type Size, type Wall } from "./room.ts";
import { draw } from "./sketch.ts";
import { countSticks, wallRuns } from "./skirting.ts";
import { countPieces, type Pieces, strips } from "./tiles.ts";

interface Job {
  room: Size;
  tile: Size;
  start: [x: number, y: number];
  doors: Door[];
  spare: number;
  box: number;
  bag: number;
  stick: number;
}

interface Plan {
  pieces: Pieces;
  order: { tiles: number; boxes: number; bags: number; sticks: number };
  skirting: Record<Wall, number[]>;
  sketch: string[];
}

/** Return the plan, or the problems that stand in its way. */
function solve(job: Job): Plan | { problems: Problem[] } {
  const { room, tile, start, doors } = job;
  const found = problems(room, doors);
  if (found.length > 0) return { problems: found };

  const columns = strips(room[0], tile[0], start[0]);
  const rows = strips(room[1], tile[1], start[1]);
  const skirting = wallRuns(room, doors);
  const tiles = Math.ceil((columns.length * rows.length * (100 + job.spare)) / 100);
  return {
    pieces: countPieces(columns, rows, tile),
    order: {
      tiles,
      boxes: Math.ceil(tiles / job.box),
      bags: Math.ceil((room[0] * room[1]) / job.bag),
      sticks: countSticks(Object.values(skirting).flat(), job.stick),
    },
    skirting,
    sketch: draw(columns, rows, tile),
  };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
