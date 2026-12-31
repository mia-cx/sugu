/** A brush stays with one vehicle until it leaves the line. */

import type { Vehicle } from "./bays.ts";

export class Brushes {
  private readonly delay: number;
  readonly drying = new Map<number, number>();
  readonly clean: Set<number>;

  constructor(size: number, delay: number) {
    this.delay = delay;
    this.clean = new Set(Array.from({ length: size }, (_, index) => index + 1));
  }

  /** Assign the lowest clean brush when a wash starts. */
  issue(vehicle: Vehicle): void {
    const number = Math.min(...this.clean);
    this.clean.delete(number);
    vehicle.brush = number;
  }

  /** Queue a used brush for cleaning, including after a partial run. */
  receive(tick: number, vehicle: Vehicle): void {
    if (vehicle.brush !== null) this.drying.set(vehicle.brush, tick + this.delay);
  }

  /** Return brushes due now, in brush order. */
  release(tick: number): number[] {
    const ready = [...this.drying]
      .filter(([, due]) => due === tick)
      .map(([number]) => number)
      .sort((a, b) => a - b);
    for (const number of ready) {
      this.drying.delete(number);
      this.clean.add(number);
    }
    return ready;
  }

  schedule(): [number: number, due: number][] {
    return [...this.drying].sort(([a], [b]) => a - b);
  }
}
