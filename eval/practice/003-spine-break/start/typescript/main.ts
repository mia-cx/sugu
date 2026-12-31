/** Lay out a spine label on one or two lines. */

import { readFileSync } from "node:fs";

interface Label {
  title: string;
  width: number;
}

interface Decoded {
  letters: string[];
  cuts: number[];
}

/** Strip the control marks and remember possible line endings. */
function decode(title: string): Decoded | { escape: number } {
  const chars = [...title];
  const letters: string[] = [];
  const cuts: number[] = [];
  let offset = 0;
  let escape = false;
  for (const [index, char] of chars.entries()) {
    if (escape) {
      if (char !== "|" && char !== "\\") return { escape: index };
      letters.push(char);
      offset += Buffer.byteLength(char);
      escape = false;
    } else if (char === "\\") {
      escape = true;
    } else if (char === "|") {
      cuts.push(offset);
    } else {
      letters.push(char);
      offset += Buffer.byteLength(char);
    }
  }
  if (escape) return { escape: chars.length };
  return { letters, cuts };
}

/** Return the printable lines or the first label error. */
function solve({ title, width }: Label): string[] | { escape: number } | { overflow: true } {
  const decoded = decode(title);
  if ("escape" in decoded) return decoded;
  const { letters, cuts } = decoded;
  if (letters.length <= width) return [letters.join("")];
  for (const cut of cuts.toReversed()) {
    if (cut <= width && letters.length - cut <= width) {
      return [letters.slice(0, cut).join(""), letters.slice(cut).join("")];
    }
  }
  return { overflow: true };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
