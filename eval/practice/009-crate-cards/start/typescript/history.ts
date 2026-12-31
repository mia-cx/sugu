/** The active slips keep their original command numbers. */

import type { Change, Register } from "./cards.ts";

export type Visit = [number: number, crate: string];
export type SealEvent = [number: number, action: "seal" | "open", crate: string];

export class Journal {
  private readonly register: Register;
  /** By number, in increasing order. */
  private readonly active = new Map<number, Change>();

  constructor(register: Register) {
    this.register = register;
  }

  /** Apply one successful slip. */
  record(number: number, change: Change): "ok" {
    this.register.update(change.after);
    this.active.set(number, change);
    return "ok";
  }

  /** A card's route includes only transfers still on the books. */
  route(item: string): Visit[] {
    const origin = this.register.origin.get(item);
    if (origin === undefined) return [];
    const visits: Visit[] = [[0, origin]];
    for (const [number, change] of this.active) {
      const destination = change.destination(item);
      if (destination !== null) visits.push([number, destination]);
    }
    return visits;
  }

  /** Show each surviving use and release of this particular seal. */
  sealLog(serial: string): SealEvent[] {
    const events: SealEvent[] = [];
    for (const [number, change] of this.active) {
      for (const [name, card] of change.before) {
        if (card.seal === serial) events.push([number, "open", name]);
        if (change.after.get(name)!.seal === serial) events.push([number, "seal", name]);
      }
    }
    return events;
  }

  /** Find the active slips that must be taken back with this one. */
  private affected(number: number): number[] {
    const resources = this.active.get(number)!.resources();
    const result = [number];
    for (const [later, change] of this.active) {
      if (later <= number) continue;
      const used = change.resources();
      if (!resources.isDisjointFrom(used)) result.push(later);
    }
    return result;
  }

  /** Roll back newest first so an earlier card wins on overlap. */
  undo(number: number): number[] | "inactive" {
    if (!this.active.has(number)) return "inactive";
    const affected = this.affected(number);
    for (const key of affected.toReversed()) {
      this.register.update(this.active.get(key)!.before);
      this.active.delete(key);
    }
    return affected;
  }
}
