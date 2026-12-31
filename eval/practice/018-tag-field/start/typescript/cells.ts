/** What a message is made of: characters as people see them, and mentions. */

const GLUE = "\u200d";
const JOINING = /^[\u0300-\u036f\ufe00-\ufe0f\u{1f3fb}-\u{1f3ff}\u200d]$/u;

export interface Mention {
  id: string;
  name: string;
}

export type Cell = string | Mention;

export function show(cell: Cell): string {
  return typeof cell === "string" ? cell : `[${cell.name}]`;
}

/** Whether this code point belongs to the character before it. */
function joins(codePoint: string): boolean {
  return JOINING.test(codePoint);
}

/** Split a text into its characters. */
export function split(text: string): string[] {
  const cells: string[] = [];
  for (const codePoint of text) {
    const last = cells.at(-1);
    const glued =
      last !== undefined && last !== "\n" && (joins(codePoint) || last.endsWith(GLUE));
    if (glued && codePoint !== "\n") {
      cells[cells.length - 1] = last + codePoint;
    } else {
      cells.push(codePoint);
    }
  }
  return cells;
}

/** The columns a cell takes up on the screen. */
export function width(cell: Cell): number {
  return cell === "\n" ? 0 : [...show(cell)].length;
}
