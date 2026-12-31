/** Physical bays and the two queues leading into them. */

export type Stage = "W" | "R";

export class Vehicle {
  readonly name: string;
  readonly wash: number;
  readonly rinse: number;
  brush: number | null = null;

  constructor(name: string, wash: number, rinse: number) {
    this.name = name;
    this.wash = wash;
    this.rinse = rinse;
  }

  duration(stage: Stage): number {
    return stage === "W" ? this.wash : this.rinse;
  }
}

interface Run {
  vehicle: Vehicle;
  ends: number;
}

export type Occupied = [
  stage: Stage,
  bay: number,
  name: string,
  brush: number | null,
  ends: number,
];

/** A numbered bank of identical bays, with some bays out of service. */
export class Bank {
  readonly stage: Stage;
  readonly numbers: number[];
  readonly down = new Set<number>();
  private readonly running = new Map<number, Run>();
  readonly line: Vehicle[] = [];

  constructor(stage: Stage, capacity: number) {
    this.stage = stage;
    this.numbers = Array.from({ length: capacity }, (_, index) => index + 1);
  }

  nextDue(): number[] {
    return [...this.running.values()].map((run) => run.ends);
  }

  /** Return working, unoccupied bays in dispatch order. */
  vacancies(): number[] {
    return this.numbers.filter((n) => !this.down.has(n) && !this.running.has(n));
  }

  /** Detach this tick's completed vehicles in bay order. */
  finish(tick: number): Vehicle[] {
    const vehicles: Vehicle[] = [];
    for (const n of this.numbers) {
      const run = this.running.get(n);
      if (run?.ends === tick) {
        vehicles.push(run.vehicle);
        this.running.delete(n);
      }
    }
    return vehicles;
  }

  accept(vehicle: Vehicle): void {
    this.line.push(vehicle);
  }

  /** Move the front of the queue into an available bay. */
  start(tick: number, bay: number): Vehicle {
    const vehicle = this.line.shift()!;
    this.running.set(bay, { vehicle, ends: tick + vehicle.duration(this.stage) });
    return vehicle;
  }

  /** Return whether a queue entry was withdrawn. */
  removeWaiting(name: string): boolean {
    const index = this.line.findIndex((vehicle) => vehicle.name === name);
    if (index === -1) return false;
    this.line.splice(index, 1);
    return true;
  }

  /** Pull a running vehicle out of its bay. */
  interrupt(name: string): Vehicle | null {
    for (const [n, { vehicle }] of this.running) {
      if (vehicle.name === name) {
        this.running.delete(n);
        return vehicle;
      }
    }
    return null;
  }

  /** A failure ends the current run. A repair only restores capacity. */
  setOnline(bay: number, online: boolean): Vehicle | null {
    if (online) {
      this.down.delete(bay);
      return null;
    }
    this.down.add(bay);
    const run = this.running.get(bay);
    this.running.delete(bay);
    return run?.vehicle ?? null;
  }

  occupied(): Occupied[] {
    return [...this.running]
      .sort(([a], [b]) => a - b)
      .map(([bay, { vehicle, ends }]) => [this.stage, bay, vehicle.name, vehicle.brush, ends]);
  }

  unavailable(): [stage: Stage, bay: number][] {
    return [...this.down].sort((a, b) => a - b).map((n) => [this.stage, n]);
  }
}
