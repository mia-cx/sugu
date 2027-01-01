/** Answer questions about a prop sheet and change it. */

import { readFileSync } from "node:fs";
import { type Entry, field, read, write } from "./sheet.ts";

type Command =
  | ["show", prop: number, name: string]
  | ["find", text: string]
  | ["set", prop: number, name: string, parts: string[]]
  | ["add", prop: number, name: string, part: string];

type Answer = string[] | number[] | "ok" | "no prop";

interface Request {
  file: string;
  commands: Command[];
}

class Sheet {
  readonly entries: Entry[];

  constructor(text: string) {
    this.entries = read(text);
  }

  /** Return the position of a field, or -1. */
  private locate(prop: number, name: string): number {
    return this.entries.findIndex((entry) => entry.prop === prop && entry.name === name);
  }

  show(prop: number, name: string): string[] {
    return this.entries[this.locate(prop, name)]?.parts ?? [];
  }

  /** Return the props with this exact part, in the order of the sheet. */
  find(text: string): number[] {
    const found = new Set<number>();
    for (const { prop, parts } of this.entries) {
      if (prop !== undefined && parts.includes(text)) found.add(prop);
    }
    return [...found];
  }

  set(prop: number, name: string, parts: string[]): "ok" | "no prop" {
    const last = this.entries.findLastIndex((entry) => entry.prop === prop);
    if (last === -1) return "no prop";
    const position = this.locate(prop, name);
    const entries = parts.length > 0 ? [field(prop, name, parts)] : [];
    if (position === -1) this.entries.splice(last + 1, 0, ...entries);
    else this.entries.splice(position, 1, ...entries);
    return "ok";
  }

  add(prop: number, name: string, part: string): "ok" | "no prop" {
    return this.set(prop, name, [...this.show(prop, name), part]);
  }

  /** Carry out one command and return its answer. */
  answer(command: Command): Answer {
    switch (command[0]) {
      case "show":
        return this.show(command[1], command[2]);
      case "find":
        return this.find(command[1]);
      case "set":
        return this.set(command[1], command[2], command[3]);
      case "add":
        return this.add(command[1], command[2], command[3]);
    }
  }
}

/** Return the answer to every command and the sheet at the end. */
function solve({ file, commands }: Request): { answers: Answer[]; file: string } {
  const sheet = new Sheet(file);
  const answers = commands.map((command) => sheet.answer(command));
  return { answers, file: write(sheet.entries) };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
