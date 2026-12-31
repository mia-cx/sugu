/** The studio's equipment: numbered shelves, valves and probes. */

const LETTERS = { shelf: "S", valve: "V", probe: "P" };

export type Kind = keyof typeof LETTERS;
export type Log = (row: string) => void;

/** Something that was needed couldn't be had. */
export class Missing extends Error {}

function numbers(count: number): Set<number> {
  return new Set(Array.from({ length: count }, (_, index) => index + 1));
}

export class Stock {
  private readonly free: Record<string, Set<number>>;
  private readonly log: Log;

  constructor(shelves: number, valves: number, probes: number, log: Log) {
    this.free = { S: numbers(shelves), V: numbers(valves), P: numbers(probes) };
    this.log = log;
  }

  /** Take the free item with the lowest number and return its name. */
  borrow(kind: Kind): string {
    const letter = LETTERS[kind];
    if (this.free[letter].size === 0) {
      this.log(`no ${kind}`);
      throw new Missing(kind);
    }
    const number = Math.min(...this.free[letter]);
    this.free[letter].delete(number);
    this.log(`take ${letter}${number}`);
    return `${letter}${number}`;
  }

  give(item: string): void {
    this.free[item[0]].add(Number(item.slice(1)));
    this.log(`give ${item}`);
  }
}
