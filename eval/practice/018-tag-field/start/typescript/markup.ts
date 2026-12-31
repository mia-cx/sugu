/** Messages as plain text: a mention is written @{id|name}, and a plain @ as @@. */

import { type Cell, split } from "./cells.ts";

const MENTION = /^([a-z0-9-]+)\|([^|{}\n]+)$/;

/** Turn marked-up text into cells. */
export function read(text: string): Cell[] {
  const cells: Cell[] = [];
  let plain = "";
  let at = 0;
  while (at < text.length) {
    if (text.startsWith("@@", at)) {
      plain += "@";
      at += 2;
    } else if (text.startsWith("@{", at)) {
      const end = text.indexOf("}", at);
      if (end < 0) break;
      const mention = MENTION.exec(text.slice(at + 2, end));
      if (mention) {
        cells.push(...split(plain), { id: mention[1], name: mention[2] });
        plain = "";
      }
      at = end + 1;
    } else {
      plain += text[at];
      at += 1;
    }
  }
  return [...cells, ...split(plain)];
}

export function write(cells: Cell[]): string {
  return cells
    .map((cell) =>
      typeof cell === "string" ? cell.replaceAll("@", "@@") : `@{${cell.id}|${cell.name}}`,
    )
    .join("");
}
