/** The walls of a room and what can be wrong with its doors. */

export type Size = [width: number, depth: number];
export type Wall = "north" | "east" | "south" | "west";
export type Door = [wall: Wall, from: number, to: number];
export type Problem = ["door", number: number];

export function wallLength([width, depth]: Size, wall: Wall): number {
  return wall === "north" || wall === "south" ? width : depth;
}

/** List the doors that don't fit their wall, numbered from 1. */
export function problems(room: Size, doors: Door[]): Problem[] {
  const found: Problem[] = [];
  for (const [index, [wall, , to]] of doors.entries()) {
    if (to > wallLength(room, wall)) found.push(["door", index + 1]);
  }
  return found;
}
