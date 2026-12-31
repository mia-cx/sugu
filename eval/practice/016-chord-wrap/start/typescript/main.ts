/** Wrap typed songs to the width of a page. */

import { readFileSync } from "node:fs";
import { wrap } from "./layout.ts";

function heading(line: string): string[] {
  const title = line.slice(1).replace(/^ +| +$/g, "");
  return [title, "=".repeat([...title].length)];
}

/** Group the lines between blank lines. A heading is a block of its own. */
function* blocks(lines: string[]): Generator<string[]> {
  let block: string[] = [];
  for (const line of lines) {
    const startsSong = line.startsWith("# ");
    const blank = /^ *$/.test(line);
    if (block.length > 0 && (startsSong || blank)) {
      yield block;
      block = [];
    }
    if (startsSong) {
      yield [line];
    } else if (!blank) {
      block.push(line);
    }
  }
  if (block.length > 0) yield block;
}

function refrain(block: string[], width: number): string[] {
  const lines = [block[0].slice(1), ...block.slice(1)];
  return lines.flatMap((line) => wrap(line, width, " ".repeat(6), " ".repeat(8)));
}

function verse(block: string[], width: number, number: number): string[] {
  const rows: string[] = [];
  let label = `${number}.`.padEnd(4);
  for (const line of block) {
    rows.push(...wrap(line, width, label, " ".repeat(6)));
    label = " ".repeat(4);
  }
  return rows;
}

function solve(text: string): string {
  const [first, ...lines] = text.split("\n");
  const width = Number(first);
  let number = 0;
  const printed: string[] = [];
  for (const block of blocks(lines)) {
    let rows: string[];
    if (block[0].startsWith("# ")) {
      number = 0;
      rows = heading(block[0]);
    } else if (block[0].startsWith(">")) {
      rows = refrain(block, width);
    } else {
      number += 1;
      rows = verse(block, width, number);
    }
    printed.push(rows.join("\n"));
  }
  return printed.join("\n\n");
}

process.stdout.write(solve(readFileSync(0, "utf8")));
