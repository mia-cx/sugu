/** Price an observing run on a single night, with 18:00 as minute zero. */

const DAY = 24 * 60;
const DUSK = 18 * 60;
export const NIGHT = 12 * 60;
const BLOCK = 15;

export interface Prices {
  minimum: number;
  rate: number;
}

/** Translate a wall time to a minute on the desk's overnight scale. */
export function minute(clock: string): number {
  const [hour, mins] = clock.split(":").map(Number);
  return (hour * 60 + mins - DUSK + DAY) % DAY;
}

export class Tariff {
  private readonly minimum: number;
  private readonly rate: number;

  constructor({ minimum, rate }: Prices) {
    this.minimum = minimum;
    this.rate = rate;
  }

  /** One minimum per booking and a flat rate for each started block. */
  charge(start: number, end: number): number {
    if (start === end) return 0;
    const blocks = Math.ceil((end - start) / BLOCK);
    return Math.max(this.minimum, blocks * this.rate);
  }
}
