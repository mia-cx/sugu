import { readFileSync } from "node:fs";
import { type Line, locate, openRows } from "./pickups.ts";

type Command = ["click" | "extend", number: number] | ["next"];

interface Session {
  lines: Line[];
  actions: Command[];
}

/** Track the two ends of the current selection. */
class Slate {
  private readonly lines: Line[];
  private anchor: number | null = null;
  private focus: number | null = null;

  constructor(lines: Line[]) {
    this.lines = lines;
  }

  private click(number: number): number[] | string {
    const row = locate(this.lines, number);
    if (typeof row === "string") return row;
    this.anchor = this.focus = row;
    return [row];
  }

  private extend(number: number): number[] | string {
    const row = locate(this.lines, number);
    if (typeof row === "string") return row;
    this.anchor ??= row;
    this.focus = row;
    const first = Math.min(this.anchor, this.focus);
    const last = Math.max(this.anchor, this.focus);
    return [...openRows(this.lines, first, last)];
  }

  private advance(): number[] | string {
    const start = this.focus === null ? 1 : this.focus + 1;
    for (const number of openRows(this.lines, start, this.lines.length)) {
      return this.click(number);
    }
    return "end";
  }

  apply(command: Command): number[] | string {
    if (command[0] === "next") return this.advance();
    if (command[0] === "extend") return this.extend(command[1]);
    return this.click(command[1]);
  }
}

/** Return one selection or error for each command on a fresh slate. */
function solve({ lines, actions }: Session): (number[] | string)[] {
  const slate = new Slate(lines);
  return actions.map((command) => slate.apply(command));
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
