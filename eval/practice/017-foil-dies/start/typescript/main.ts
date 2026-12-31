/** Run a job from a flat proof through the last press operation. */

import { readFileSync } from "node:fs";
import { type Position, Sheet, type Side } from "./paper.ts";
import { type Mark, Press, type Ticket } from "./report.ts";

type Command =
  | ["stamp", colour: string, side: Side, x: number, y: number, mask: string[]]
  | ["punch", x: number, y: number, mask: string[]]
  | ["fold", edge: string, amount: number, direction: string]
  | ["proof"];

interface Input {
  size: [width: number, height: number];
  marks: Mark[];
  commands: Command[];
}

type Output =
  | { mark: number; error: string }
  | { command: number; error: string }
  | { proofs: Ticket[]; final: Ticket };

/** Stop the job and identify the first rejected instruction. */
class Invalid extends Error {}

/** Grid positions touched by a die, before clipping. */
function* cells(left: number, top: number, mask: string[]): Generator<Position> {
  for (const [dy, row] of mask.entries()) {
    for (const [dx, symbol] of [...row].entries()) {
      if (symbol === "#") yield [left + dx, top + dy];
    }
  }
}

function checkDie(mask: string[]): void {
  const width = mask[0]?.length;
  if (!width || mask.some((row) => row.length !== width)) throw new Invalid("shape");
  if (mask.some((row) => /[^.#]/.test(row))) throw new Invalid("symbol");
}

class Job {
  private readonly sheet: Sheet;
  private readonly press: Press;
  private readonly proofs: Ticket[] = [];

  constructor([width, height]: Input["size"]) {
    this.sheet = new Sheet(width, height);
    this.press = new Press(this.sheet);
  }

  register(marks: Mark[]): Output | null {
    for (const [index, [name, side, x, y]] of marks.entries()) {
      const error = this.press.register(name, side, [x, y]);
      if (error) return { mark: index + 1, error };
    }
    return null;
  }

  private execute(number: number, command: Command): void {
    switch (command[0]) {
      case "proof":
        this.proofs.push(this.press.proof());
        break;
      case "stamp": {
        const [, colour, side, x, y, mask] = command;
        checkDie(mask);
        this.press.stamp(number, colour, side, cells(x, y, mask));
        break;
      }
      case "punch": {
        const [, x, y, mask] = command;
        checkDie(mask);
        this.sheet.punch(cells(x, y, mask));
        break;
      }
      case "fold":
        throw new Invalid("fold");
    }
  }

  run(commands: Command[]): Output {
    for (const [index, command] of commands.entries()) {
      try {
        this.execute(index + 1, command);
      } catch (error) {
        if (!(error instanceof Invalid)) throw error;
        return { command: index + 1, error: error.message };
      }
    }
    return { proofs: this.proofs, final: this.press.proof() };
  }
}

/** Return all requested proofs and the last state, or just the first error. */
function solve(value: Input): Output {
  const job = new Job(value.size);
  return job.register(value.marks) ?? job.run(value.commands);
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
