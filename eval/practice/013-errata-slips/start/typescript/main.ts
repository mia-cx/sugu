/** Locate the printer's slips against the unchanged page proof. */

import { readFileSync } from "node:fs";

type Slip = [quote: string, left: string, right: string, text: string];

interface Bundle {
  page: string;
  slips: Slip[];
}

interface Mark {
  start: number;
  end: number;
  text: string;
}

type Problem = "blank" | "absent" | "taken" | "tie";
type Score = [sum: number, smaller: number];

function overlaps(mark: Mark, other: Mark): boolean {
  return mark.start < other.end && other.start < mark.end;
}

/** Count consecutive matching characters from the start. */
function matching(left: ArrayLike<string>, right: ArrayLike<string>): number {
  let count = 0;
  while (count < left.length && count < right.length && left[count] === right[count]) count++;
  return count;
}

function score(page: string, mark: Mark, left: string, right: string): Score {
  const before = matching([...page.slice(0, mark.start)].reverse(), [...left].reverse());
  const after = matching(page.slice(mark.end), right);
  return [before + after, Math.min(before, after)];
}

function* matches(page: string, quote: string, text: string): Generator<Mark> {
  let start = page.indexOf(quote);
  while (start !== -1) {
    yield { start, end: start + quote.length, text };
    start = page.indexOf(quote, start + 1);
  }
}

function locate(page: string, [quote, left, right, text]: Slip, accepted: Mark[]): Mark | Problem {
  if (!quote) return "blank";
  const candidates = [...matches(page, quote, text)];
  if (candidates.length === 0) return "absent";
  const available = candidates.filter((mark) => !accepted.some((old) => overlaps(mark, old)));
  if (available.length === 0) return "taken";
  const ranked = available
    .map((mark) => ({ mark, rank: score(page, mark, left, right) }))
    .sort((a, b) => compare(b.rank, a.rank));
  if (ranked.length > 1 && compare(ranked[0].rank, ranked[1].rank) === 0) return "tie";
  return ranked[0].mark;
}

function compare(a: Score, b: Score): number {
  return a[0] - b[0] || a[1] - b[1];
}

/** Apply non-overlapping edits from left to right. */
function printPage(page: string, accepted: Mark[]): string {
  let cursor = 0;
  const pieces: string[] = [];
  for (const mark of accepted.toSorted((a, b) => a.start - b.start)) {
    pieces.push(page.slice(cursor, mark.start), mark.text);
    cursor = mark.end;
  }
  pieces.push(page.slice(cursor));
  return pieces.join("");
}

/** Return the revised proof and one finding per slip. */
function solve({ page, slips }: Bundle): { page: string; results: (number | Problem)[] } {
  const accepted: Mark[] = [];
  const findings: (number | Problem)[] = [];
  for (const slip of slips) {
    const mark = locate(page, slip, accepted);
    if (typeof mark === "string") {
      findings.push(mark);
    } else {
      findings.push(mark.start + 1);
      accepted.push(mark);
    }
  }
  return { page: printPage(page, accepted), results: findings };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
