/** A prop sheet as a list of entries. Whatever isn't changed keeps its lines. */

import { fold, joinParts, splitParts } from "./fields.ts";

/** A prop line, a field, or a line without meaning, with its lines in the file. */
export interface Entry {
  lines: string[];
  prop?: number;
  name?: string;
  parts: string[];
}

/** A folded line goes on with the last part and may bring more. */
function carryOn(entry: Entry, line: string): void {
  const [first, ...others] = splitParts(line.slice(1));
  entry.lines.push(line);
  entry.parts[entry.parts.length - 1] += first;
  entry.parts.push(...others);
}

export function field(prop: number, name: string, parts: string[]): Entry {
  return { lines: fold(`${name}=${joinParts(parts)}`), prop, name, parts };
}

export function read(text: string): Entry[] {
  const entries: Entry[] = [];
  let prop: number | undefined;
  // Nothing follows the last line break.
  for (const line of text.split("\n").slice(0, -1)) {
    if (line.startsWith(" ")) {
      carryOn(entries[entries.length - 1], line);
    } else if (line.startsWith("prop ")) {
      prop = Number(line.slice(5));
      entries.push({ lines: [line], prop, parts: [] });
    } else if (line === "" || line.startsWith("#")) {
      entries.push({ lines: [line], parts: [] });
    } else {
      const equals = line.indexOf("=");
      const parts = splitParts(line.slice(equals + 1));
      entries.push({ lines: [line], prop, name: line.slice(0, equals), parts });
    }
  }
  return entries;
}

export function write(entries: Entry[]): string {
  return entries.flatMap(({ lines }) => lines.map((line) => `${line}\n`)).join("");
}
