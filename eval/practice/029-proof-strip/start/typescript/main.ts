/** Find readings on a proof strip without splitting a piece of type. */

import { readFileSync } from "node:fs";

interface Search {
  reading: string;
  strips: string[];
}

/** One piece of type in lower case, with its span in the original text. */
interface Piece {
  letter: string;
  start: number;
  end: number;
}

type Span = [start: number, end: number];

const LETTER = /^[a-záéíóúäëïöüæœßA-ZÁÉÍÓÚÄËÏÖÜÆŒẞ]$/;
const VOWEL = /^[aeiou]$/i;
/** A combining acute or diaeresis. */
const MARK = /^[\u0301\u0308]$/;

/**
 * Return the pieces of a text, or null if anything in it can't be read.
 * Only a pattern can have question marks.
 */
function read(text: string, { pattern = false } = {}): Piece[] | null {
  const pieces: Piece[] = [];
  const chars = [...text];
  let position = 0;
  while (position < chars.length) {
    const start = position;
    let letter = chars[position++];
    if (letter === " " || letter === "-") continue;
    if (letter === "?" && pattern) {
      pieces.push({ letter, start, end: position });
      continue;
    }
    if (!LETTER.test(letter)) return null;
    if (position < chars.length && MARK.test(chars[position])) {
      if (!VOWEL.test(letter)) return null;
      letter = (letter + chars[position++]).normalize("NFC");
    }
    pieces.push({ letter: letter.toLowerCase(), start, end: position });
  }
  return pieces;
}

/** Compare one piece of type at a time. Return where the match ends in the text. */
function matchEnd(row: Piece[], pattern: Piece[], first: number): number | null {
  const end = first + pattern.length;
  if (end > row.length) return null;
  const same = pattern.every(
    ({ letter }, index) => letter === "?" || letter === row[first + index].letter,
  );
  return same ? row[end - 1].end : null;
}

function highlights(text: string, pattern: Piece[]): Span[] | "damaged" {
  const row = read(text);
  if (!row) return "damaged";
  const spans: Span[] = [];
  for (const [index, { start }] of row.entries()) {
    const end = matchEnd(row, pattern, index);
    if (end !== null) spans.push([start, end]);
  }
  return spans;
}

/** Validate the reading first, then report each strip independently. */
function solve({ reading, strips }: Search): (Span[] | "damaged")[] | "invalid" | "empty" {
  const pattern = read(reading, { pattern: true });
  if (!pattern) return "invalid";
  if (pattern.length === 0) return "empty";
  return strips.map((text) => highlights(text, pattern));
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
