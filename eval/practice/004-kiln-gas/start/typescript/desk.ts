/** Carries out the commands of one evening. */

import { Bisque, type Firing, Glaze, Tile } from "./firings.ts";
import { Stock } from "./stock.ts";

export interface Equipment {
  shelves: number;
  valves: number;
  probes: number;
}

type Start =
  | ["bisque", name: string, shelves: number, target: number]
  | ["glaze", name: string, shelves: number, target: number, spread: number]
  | ["tile", name: string, target: number];

type Tend =
  | ["read", name: string, readings: number[]]
  | ["swap", name: string, place: number]
  | ["stop", name: string];

export type Command = Start | Tend | ["list"];

export class Desk {
  private page: string[] = [];
  private readonly stock: Stock;
  private readonly firings = new Map<string, Firing>();

  constructor({ shelves, valves, probes }: Equipment) {
    this.stock = new Stock(shelves, valves, probes, this.log);
  }

  private readonly log = (row: string): void => {
    this.page.push(row);
  };

  /** Carry out one command and return what was logged. */
  do(command: Command): string[] {
    this.page = [];
    switch (command[0]) {
      case "bisque":
      case "glaze":
      case "tile":
        this.start(command);
        break;
      case "list":
        this.list();
        break;
      default:
        this.tend(command);
    }
    return this.page;
  }

  private start(command: Start): void {
    const name = command[1];
    if (this.firings.has(name)) {
      this.log("busy");
      return;
    }
    const firing = this.prepare(command);
    if (firing.light()) this.firings.set(name, firing);
  }

  private prepare(command: Start): Firing {
    switch (command[0]) {
      case "bisque":
        return new Bisque(this.stock, this.log, command[2], command[3]);
      case "glaze":
        return new Glaze(this.stock, this.log, command[2], command[3], command[4]);
      case "tile":
        return new Tile(this.stock, this.log, command[2]);
    }
  }

  private tend(command: Tend): void {
    const name = command[1];
    const firing = this.firings.get(name);
    if (!firing) {
      this.log("not firing");
      return;
    }
    if (command[0] === "read") {
      firing.read(command[2]);
    } else if (command[0] === "swap") {
      firing.swap(command[2]);
    } else if (command[0] === "stop") {
      firing.finish("stopped");
    }
    if (firing.state === "out") this.firings.delete(name);
  }

  private list(): void {
    for (const [name, firing] of this.firings) {
      this.log(`${name} ${firing.state} ${firing.heat ?? "-"} ${firing.probes.join(" ")}`);
    }
  }
}
