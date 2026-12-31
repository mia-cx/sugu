/** Break lines of text between words. */

/** Return the rows for one line. `first` and `rest` are what the rows start with. */
export function wrap(line: string, width: number, first: string, rest: string): string[] {
  const rows: string[] = [];
  let row = first;
  let empty = true;
  for (const word of line.split(" ").filter(Boolean)) {
    if (!empty && [...row].length + 1 + [...word].length > width) {
      rows.push(row);
      row = rest;
      empty = true;
    }
    row += empty ? word : ` ${word}`;
    empty = false;
  }
  return [...rows, row.trimEnd()];
}
