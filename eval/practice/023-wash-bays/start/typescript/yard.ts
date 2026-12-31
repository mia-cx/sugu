/** Fleet dispatch. Events at one tick settle before any bay is filled. */

import { Bank, type Occupied, type Stage, Vehicle } from "./bays.ts";
import { Brushes } from "./brushes.ts";

export interface Config {
  wash: number;
  rinse: number;
  brushes: number;
  delay: number;
}

export type Event =
  | [tick: number, "arrive", name: string, wash: number, rinse: number]
  | [tick: number, "cancel", name: string]
  | [tick: number, "down" | "up", stage: Stage, bay: number];

type Row = (string | number | null)[];

export interface Report {
  log: Row[];
  waiting: string[];
  transfer: [name: string, brush: number | null][];
  running: Occupied[];
  down: [stage: Stage, bay: number][];
  clean: number[];
  cleaning: [brush: number, due: number][];
}

export class Yard {
  private readonly wash: Bank;
  private readonly rinse: Bank;
  private readonly brushes: Brushes;
  private readonly names = new Set<string>();
  private readonly log: Row[] = [];
  tick = 0;

  constructor(config: Config) {
    this.wash = new Bank("W", config.wash);
    this.rinse = new Bank("R", config.rinse);
    this.brushes = new Brushes(config.brushes, config.delay);
  }

  private emit(...row: Row): void {
    this.log.push([this.tick, ...row]);
  }

  private release(vehicle: Vehicle): void {
    if (vehicle.brush !== null) {
      this.emit("cleaning", vehicle.brush);
      this.brushes.receive(this.tick, vehicle);
    }
  }

  /** Settle equipment returns, departures and transfers in that order. */
  complete(): void {
    for (const number of this.brushes.release(this.tick)) {
      this.emit("clean", number);
    }
    for (const vehicle of this.rinse.finish(this.tick)) {
      this.emit("done", vehicle.name);
      this.release(vehicle);
    }
    for (const vehicle of this.wash.finish(this.tick)) {
      this.emit("ready", vehicle.name);
      this.rinse.accept(vehicle);
    }
  }

  private arrive(name: string, wash: number, rinse: number): void {
    if (this.names.has(name)) {
      this.emit("duplicate", name);
      return;
    }
    this.names.add(name);
    this.wash.accept(new Vehicle(name, wash, rinse));
    this.emit("queued", name);
  }

  private cancel(name: string): void {
    if (this.wash.removeWaiting(name) || this.rinse.removeWaiting(name)) {
      this.emit("cancel", name);
      return;
    }
    const vehicle = this.wash.interrupt(name) ?? this.rinse.interrupt(name);
    if (!vehicle) {
      this.emit("absent", name);
      return;
    }
    this.emit("cancel", name);
    this.release(vehicle);
  }

  private equipment(action: "down" | "up", stage: Stage, bay: number): void {
    const bank = stage === "W" ? this.wash : this.rinse;
    if (!bank.numbers.includes(bay)) {
      this.emit("invalid", stage, bay);
      return;
    }
    const online = action === "up";
    if (online !== bank.down.has(bay)) {
      this.emit("unchanged", stage, bay);
      return;
    }
    this.emit(action, stage, bay);
    const vehicle = bank.setOnline(bay, online);
    if (vehicle) {
      this.emit("failed", vehicle.name);
      this.release(vehicle);
    }
  }

  handle(event: Event): void {
    if (event[1] === "arrive") {
      this.arrive(event[2], event[3], event[4]);
    } else if (event[1] === "cancel") {
      this.cancel(event[2]);
    } else {
      this.equipment(event[1], event[2], event[3]);
    }
  }

  /** Give rinse bays their waiting vehicles before issuing new brushes. */
  dispatch(): void {
    for (const bank of [this.rinse, this.wash]) {
      for (const bay of bank.vacancies()) {
        if (bank.line.length === 0) break;
        if (bank === this.wash && this.brushes.clean.size === 0) break;
        const vehicle = bank.start(this.tick, bay);
        if (bank === this.wash) this.brushes.issue(vehicle);
        this.emit("start", bank.stage, bay, vehicle.name, vehicle.brush);
      }
    }
  }

  /** Only live runs and cleaning cycles can wake an idle yard. */
  deadlines(): number[] {
    return [...this.brushes.drying.values(), ...this.rinse.nextDue(), ...this.wash.nextDue()];
  }

  report(): Report {
    return {
      log: this.log,
      waiting: this.wash.line.map((vehicle) => vehicle.name),
      transfer: this.rinse.line.map((vehicle) => [vehicle.name, vehicle.brush]),
      running: [...this.wash.occupied(), ...this.rinse.occupied()],
      down: [...this.wash.unavailable(), ...this.rinse.unavailable()],
      clean: [...this.brushes.clean].sort((a, b) => a - b),
      cleaning: this.brushes.schedule(),
    };
  }
}
