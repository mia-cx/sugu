/** A seating plan, and the edits that people make to it on a phone. */

export type Edit =
  | ["invite" | "cancel" | "unseat", guest: string]
  | ["seat", guest: string, table: string]
  | ["swap", one: string, other: string]
  | ["table", name: string, seats: number]
  | ["remove", table: string]
  | ["undo"];

/** An edit that can't be made. */
class Problem extends Error {}

export class Plan {
  /** The number of seats by name. */
  readonly tables: Map<string, number>;
  /** The table by name, or null without a seat. */
  readonly guests: Map<string, string | null>;

  constructor(tables: Iterable<[string, number]>, guests: Iterable<[string, string | null]>) {
    this.tables = new Map(tables);
    this.guests = new Map(guests);
  }

  copy(): Plan {
    return new Plan(this.tables, this.guests);
  }

  at(table: string): string[] {
    return [...this.guests].filter(([, place]) => place === table).map(([guest]) => guest);
  }

  private needGuest(guest: string): void {
    if (!this.guests.has(guest)) throw new Problem("no such guest");
  }

  private needTable(table: string): void {
    if (!this.tables.has(table)) throw new Problem("no such table");
  }

  invite(guest: string): void {
    if (this.guests.has(guest)) throw new Problem("already invited");
    this.guests.set(guest, null);
  }

  cancel(guest: string): void {
    this.needGuest(guest);
    this.guests.delete(guest);
  }

  seat(guest: string, table: string): void {
    this.needGuest(guest);
    this.needTable(table);
    const others = this.at(table).filter((other) => other !== guest);
    if (others.length >= this.tables.get(table)!) throw new Problem("table full");
    this.guests.set(guest, table);
  }

  unseat(guest: string): void {
    this.needGuest(guest);
    this.guests.set(guest, null);
  }

  swap(one: string, other: string): void {
    this.needGuest(one);
    this.needGuest(other);
    const place = this.guests.get(one) ?? null;
    this.guests.set(one, this.guests.get(other) ?? null);
    this.guests.set(other, place);
  }

  table(name: string, seats: number): void {
    if (this.at(name).length > seats) throw new Problem("too small");
    this.tables.set(name, seats);
  }

  remove(table: string): void {
    this.needTable(table);
    for (const guest of this.at(table)) this.guests.set(guest, null);
    this.tables.delete(table);
  }
}

/** One person's copy of the plan. */
export class Phone {
  plan: Plan;
  private readonly earlier: Plan[] = [];

  constructor(plan: Plan) {
    this.plan = plan;
  }

  /** Make all edits that are possible. Return the others as [number, problem]. */
  make(edits: Edit[]): [number: number, problem: string][] {
    const problems: [number, string][] = [];
    for (const [index, edit] of edits.entries()) {
      try {
        this.edit(edit);
      } catch (error) {
        if (!(error instanceof Problem)) throw error;
        problems.push([index + 1, error.message]);
      }
    }
    return problems;
  }

  private edit(edit: Edit): void {
    if (edit[0] === "undo") {
      const plan = this.earlier.pop();
      if (!plan) throw new Problem("nothing to undo");
      this.plan = plan;
      return;
    }
    const changed = this.plan.copy();
    switch (edit[0]) {
      case "invite":
      case "cancel":
      case "unseat":
      case "remove":
        changed[edit[0]](edit[1]);
        break;
      case "seat":
      case "swap":
        changed[edit[0]](edit[1], edit[2]);
        break;
      case "table":
        changed.table(edit[1], edit[2]);
        break;
    }
    this.earlier.push(this.plan);
    this.plan = changed;
  }
}
