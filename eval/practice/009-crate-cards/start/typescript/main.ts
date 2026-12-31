/** Process crate cards in desk order. Failed commands leave no slip. */

import { readFileSync } from "node:fs";
import { type CardRow, type Change, type Crate, type Move, Register, Rejected } from "./cards.ts";
import { Journal, type SealEvent, type Visit } from "./history.ts";

type Slip = ["pack", moves: Move[]] | ["seal" | "open", name: string, serial: string];

type Command =
  | Slip
  | ["undo", number: number]
  | ["cards"]
  | ["route", item: string]
  | ["seal-log", serial: string];

type Reply = string | number[] | CardRow[] | Visit[] | SealEvent[];

interface Input {
  crates: Crate[];
  commands: Command[];
}

class Desk {
  private readonly register: Register;
  private readonly journal: Journal;

  constructor(crates: Crate[]) {
    this.register = new Register(crates);
    this.journal = new Journal(this.register);
  }

  /** Build a change without touching the displayed cards. */
  private prepare(slip: Slip): Change {
    switch (slip[0]) {
      case "seal":
        return this.register.fasten(slip[1], slip[2]);
      case "open":
        return this.register.open(slip[1], slip[2]);
      case "pack":
        return this.register.pack(slip[1]);
    }
  }

  process(number: number, command: Command): Reply {
    switch (command[0]) {
      case "cards":
        return this.register.display();
      case "route":
        return this.journal.route(command[1]);
      case "seal-log":
        return this.journal.sealLog(command[1]);
      case "undo":
        return this.journal.undo(command[1]);
    }

    let change: Change;
    try {
      change = this.prepare(command);
    } catch (error) {
      if (!(error instanceof Rejected)) throw error;
      return error.message;
    }
    return this.journal.record(number, change);
  }
}

/** Return one reply for each instruction on a fresh register. */
function solve({ crates, commands }: Input): Reply[] {
  const desk = new Desk(crates);
  return commands.map((command, index) => desk.process(index + 1, command));
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
