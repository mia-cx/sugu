/** The three kinds of firing. Each takes its own equipment and judges its own readings. */

import { type Kind, type Log, Missing, type Stock } from "./stock.ts";

const COOL = 100;

export abstract class Firing {
  private readonly stock: Stock;
  protected readonly log: Log;
  private readonly target: number;
  /** In the order they were taken. */
  private readonly items: string[] = [];
  readonly probes: string[] = [];
  state: "burning" | "cooling" | "out" = "burning";
  heat: number | null = null;

  constructor(stock: Stock, log: Log, target: number) {
    this.stock = stock;
    this.log = log;
    this.target = target;
  }

  protected abstract collect(): void;

  /** Take everything that's needed, or put it all back. Tell whether it worked. */
  light(): boolean {
    try {
      this.collect();
    } catch (error) {
      if (!(error instanceof Missing)) throw error;
      this.give(this.items);
      return false;
    }
    this.log("lit");
    return true;
  }

  protected take(kind: Kind, count = 1): void {
    for (let taken = 0; taken < count; taken++) {
      this.items.push(this.stock.borrow(kind));
    }
  }

  protected takeProbe(): void {
    this.take("probe");
    this.probes.push(this.items[this.items.length - 1]);
  }

  private give(items: string[]): void {
    for (const item of items.toReversed()) {
      this.items.splice(this.items.indexOf(item), 1);
      this.stock.give(item);
    }
  }

  swap(place: number): void {
    if (place < 1 || place > this.probes.length) {
      this.log("no place");
      return;
    }
    let probe: string;
    try {
      probe = this.stock.borrow("probe");
    } catch (error) {
      if (!(error instanceof Missing)) throw error;
      return;
    }
    const old = this.probes[place - 1];
    this.probes[place - 1] = probe;
    this.items.push(probe);
    this.give([old]);
  }

  private closeValves(): void {
    this.give(this.items.filter((item) => item.startsWith("V")));
  }

  finish(reason: string): void {
    this.log(reason);
    this.state = "out";
    this.give(this.items);
  }

  read(readings: number[]): void {
    this.heat = readings[0];
    this.log(`heat ${this.heat}`);
    if (this.state === "burning" && this.heat >= this.target) {
      this.reached();
    } else if (this.state === "cooling" && this.heat <= COOL) {
      this.finish("done");
    }
  }

  protected reached(): void {
    this.log("hot");
    this.state = "cooling";
    this.closeValves();
  }
}

export class Bisque extends Firing {
  private readonly shelves: number;

  constructor(stock: Stock, log: Log, shelves: number, target: number) {
    super(stock, log, target);
    this.shelves = shelves;
  }

  protected collect(): void {
    this.take("shelf", this.shelves);
    this.take("valve");
    this.takeProbe();
  }
}

/** Has a probe at the top and one at the bottom, and mustn't burn unevenly. */
export class Glaze extends Firing {
  private readonly shelves: number;
  private readonly spread: number;

  constructor(stock: Stock, log: Log, shelves: number, target: number, spread: number) {
    super(stock, log, target);
    this.shelves = shelves;
    this.spread = spread;
  }

  protected collect(): void {
    this.take("shelf", this.shelves);
    this.take("valve", 2);
    this.takeProbe();
    this.takeProbe();
  }

  read(readings: number[]): void {
    const [top, bottom] = readings;
    if (this.state === "burning" && Math.abs(top - bottom) > this.spread) {
      this.heat = Math.floor((top + bottom) / 2);
      this.log(`heat ${this.heat}`);
      this.finish("uneven");
      return;
    }
    super.read([Math.floor((top + bottom) / 2)]);
  }
}

/** A quick test. The tile is pulled out as soon as it's hot enough. */
export class Tile extends Firing {
  protected collect(): void {
    this.takeProbe();
    this.take("valve");
  }

  protected reached(): void {
    this.finish("done");
  }
}
