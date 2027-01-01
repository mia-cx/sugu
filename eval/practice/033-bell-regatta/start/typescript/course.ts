/** Movement and prizes for a straight river course. */

export type Bell = [square: number, purse: number];
/** One share per crew, in seat order. */
export type Award = [square: number, shares: number[]];

export class Course {
  private readonly currents: Map<number, number>;
  private bells: Bell[];

  constructor(currents: [square: number, push: number][], bells: Bell[]) {
    this.currents = new Map(currents);
    this.bells = bells;
  }

  /** Apply one current at the end of the stroke, even if it runs upstream. */
  private landing(start: number, stroke: number, bonus: number): number {
    if (stroke === 0) return start;
    const square = start + stroke + bonus;
    return Math.max(0, square + (this.currents.get(square) ?? 0));
  }

  /** Move crews in seat order. */
  advance(positions: number[], strokes: number[]): number[] {
    const landings = [...positions];
    for (const [seat, stroke] of strokes.entries()) {
      const rowing = new Set(landings.filter((_, other) => strokes[other] > 0));
      const start = landings[seat];
      landings[seat] = this.landing(start, stroke, wake(start, rowing));
    }
    return landings;
  }

  /** Split each purse separately, beginning at the marker each time. */
  awards(landings: number[], marker: number): Award[] {
    const front = Math.max(...landings);
    const leaders = clockwiseLeaders(landings, front, marker);
    // Only bells reached for the first time are still on the course.
    return this.bells
      .filter(([square]) => square <= front)
      .map(([square, purse]) => [square, split(purse, leaders, landings.length)]);
  }

  /** Bells are listed upriver in increasing square order. */
  remove(awards: Award[]): void {
    this.bells = this.bells.slice(awards.length);
  }
}

/** The water one square behind a moving boat carries the next crew. */
function wake(start: number, rowing: Set<number>): number {
  return rowing.has(start + 1) ? 1 : 0;
}

/** List the crews at the front in priority order for odd coins. */
function clockwiseLeaders(positions: number[], front: number, marker: number): number[] {
  return positions
    .map((_, distance) => (marker + distance) % positions.length)
    .filter((seat) => positions[seat] === front);
}

/** Return one share per crew in fixed seat order. */
function split(purse: number, leaders: number[], count: number): number[] {
  const shares = new Array<number>(count).fill(0);
  const extra = purse % leaders.length;
  for (const [place, seat] of leaders.entries()) {
    shares[seat] = Math.floor(purse / leaders.length) + (place < extra ? 1 : 0);
  }
  return shares;
}
