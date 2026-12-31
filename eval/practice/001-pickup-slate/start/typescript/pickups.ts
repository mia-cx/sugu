export type Status = "open" | "hidden" | "signed";
export type Line = [actor: string, start: number, end: number, status: Status];

/** Yield open script numbers in the inclusive interval. */
export function* openRows(lines: Line[], first: number, last: number): Generator<number> {
  for (let number = first; number <= last; number++) {
    if (lines[number - 1][3] === "open") yield number;
  }
}

/** Return the selected row or the reason it is unavailable. */
export function locate(lines: Line[], number: number): number | Status | "missing" {
  if (number < 1 || number > lines.length) return "missing";
  const status = lines[number - 1][3];
  if (status !== "open") return status;
  return number;
}
