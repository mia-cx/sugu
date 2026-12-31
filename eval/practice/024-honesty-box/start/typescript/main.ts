/** The weekly report on stalls without staff. */

import { readFileSync } from "node:fs";

type Sheet = [
  stall: string,
  day: number,
  item: string,
  putOut: number,
  left: number,
  price: number,
];
type Query = [stall: string, day: number, item: string];

interface Week {
  sheets: Sheet[];
  tins: [stall: string, day: number, pence: number][];
}

interface Batch {
  item: string;
  count: number;
  price: number;
}

interface Tin {
  day: number;
  pence: number;
}

interface Stall {
  stall: string;
  sold: Record<string, number>;
  owed: number;
  taken: number;
  short: number;
  worst: number | null;
}

function key(stall: string, day: number): string {
  return `${stall} ${day}`;
}

/** Add a value to the list under a key. */
function append<T>(lists: Map<string, T[]>, key: string, value: T): void {
  const list = lists.get(key);
  if (list) list.push(value);
  else lists.set(key, [value]);
}

/** Sort the batches by stall and day, and set aside the lines that can't be right. */
function readSheets(lines: Sheet[]): { batches: Map<string, Batch[]>; queries: Query[] } {
  const batches = new Map<string, Batch[]>();
  const queries: Query[] = [];
  for (const [stall, day, item, putOut, left, price] of lines) {
    if (left > putOut) {
      queries.push([stall, day, item]);
    } else {
      append(batches, key(stall, day), { item, count: putOut - left, price });
    }
  }
  return { batches, queries };
}

function reportStall(name: string, tins: Tin[], batches: Map<string, Batch[]>): Stall {
  const sold = new Map<string, number>();
  const shortOn = new Map<number, number>();
  let owed = 0;
  let taken = 0;
  for (const { day, pence } of tins) {
    let short = shortOn.get(day) ?? 0;
    for (const { item, count, price } of batches.get(key(name, day)) ?? []) {
      sold.set(item, (sold.get(item) ?? 0) + count);
      owed += count * price;
      short += count * price;
    }
    taken += pence;
    shortOn.set(day, short - pence);
  }
  const [worst] = [...shortOn]
    .filter(([, short]) => short > 0)
    .sort(([dayA, shortA], [dayB, shortB]) => shortB - shortA || dayA - dayB);
  return {
    stall: name,
    sold: Object.fromEntries(sold),
    owed,
    taken,
    short: owed - taken,
    worst: worst?.[0] ?? null,
  };
}

function solve(week: Week): { stalls: Stall[]; queries: Query[] } {
  const { batches, queries } = readSheets(week.sheets);
  const tins = new Map<string, Tin[]>(week.sheets.map(([stall]) => [stall, []]));
  for (const [stall, day, pence] of week.tins) append(tins, stall, { day, pence });
  const stalls = [...tins.keys()].sort().map((name) => reportStall(name, tins.get(name)!, batches));
  return { stalls, queries };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
