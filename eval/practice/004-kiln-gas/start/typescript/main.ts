/** Replay an evening in the pottery studio. */

import { readFileSync } from "node:fs";
import { type Command, Desk, type Equipment } from "./desk.ts";

interface Evening extends Equipment {
  commands: Command[];
}

function solve(evening: Evening): string[][] {
  const desk = new Desk(evening);
  return evening.commands.map((command) => desk.do(command));
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
