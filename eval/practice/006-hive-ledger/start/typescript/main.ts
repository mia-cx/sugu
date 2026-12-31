/** Answer a list of commands to the hive ledger. */

import { readFileSync } from "node:fs";
import { type Hives, Ledger, Problem } from "./ledger.ts";

type Command =
  | ["add", hive: string, place: number]
  | ["move", frame: number, hive: string, place: number]
  | ["melt", frame: number]
  | ["open" | "close" | "abandon" | "undo" | "redo" | "show"];

interface Request {
  hives: Hives;
  room: number;
  commands: Command[];
}

type Answer = "ok" | number | Hives | { problem: string };

function perform(ledger: Ledger, command: Command): number | Hives | void {
  switch (command[0]) {
    case "add":
      return ledger.add(command[1], command[2]);
    case "move":
      return ledger.move(command[1], command[2], command[3]);
    case "melt":
      return ledger.melt(command[1]);
    default:
      return ledger[command[0]]();
  }
}

function answer(ledger: Ledger, command: Command): Answer {
  try {
    return perform(ledger, command) ?? "ok";
  } catch (error) {
    if (!(error instanceof Problem)) throw error;
    return { problem: error.message };
  }
}

function solve({ hives, room, commands }: Request): Answer[] {
  const ledger = new Ledger(hives, room);
  return commands.map((command) => answer(ledger, command));
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
