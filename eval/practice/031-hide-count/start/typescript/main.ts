/** Summarise the latest returns from the bird hides. */

import { readFileSync } from "node:fs";

type Card = [hide: string, bird: string, revision: number, count: number];
type HideRow = [hide: string, birds: number, species: number];
type BirdRow = [bird: string, peak: number, hides: string[]];

interface Reports {
  hides: HideRow[];
  birds: BirdRow[];
  bad: number[];
}

const byName = ([a]: [string, ...unknown[]], [b]: [string, ...unknown[]]) => (a < b ? -1 : 1);

/** Keep the most recent usable card for each hide and species. */
function observations(cards: Card[]): Card[] {
  const latest = new Map<string, Card>();
  for (const card of cards) {
    const [hide, bird, revision, count] = card;
    if (count < 0) continue;
    const key = `${hide} ${bird}`;
    const kept = latest.get(key);
    if (!kept || revision >= kept[2]) latest.set(key, card);
  }
  return [...latest.values()];
}

function hideReport(cards: Card[]): HideRow[] {
  const rows = new Map<string, HideRow>();
  for (const [hide, , , count] of observations(cards)) {
    const [, birds, species] = rows.get(hide) ?? [hide, 0, 0];
    rows.set(hide, [hide, birds + count, species + Number(count > 0)]);
  }
  return [...rows.values()].sort(byName);
}

function birdReport(cards: Card[]): BirdRow[] {
  const sightings = Map.groupBy(observations(cards), ([, bird]) => bird);
  const rows = [...sightings].map(([bird, records]): BirdRow => {
    const peak = Math.max(...records.map(([, , , count]) => count));
    const tied = records.filter(([, , , count]) => count === peak).map(([hide]) => hide);
    return [bird, peak, tied.sort()];
  });
  return rows.sort(byName);
}

/** Make both reports from the same bundle of cards. */
function solve({ cards }: { cards: Card[] }): Reports {
  return {
    hides: hideReport(cards),
    birds: birdReport(cards),
    bad: cards.flatMap(([, , , count], index) => (count < -1 ? [index + 1] : [])),
  };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
