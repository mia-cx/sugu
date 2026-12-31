/** Put the plans of two phones together again. */

import { Plan } from "./plan.ts";

export type Conflict = [kind: "table" | "guest", name: string];
export type Unseated = [guest: string, table: string];

/** Take what either side changed. Where both changed it differently, the old value stays. */
function mergeValues<T>(
  kind: Conflict[0],
  base: Map<string, T>,
  one: Map<string, T>,
  other: Map<string, T>,
  conflicts: Conflict[],
): Map<string, T> {
  const merged = new Map<string, T>();
  const names = new Set([...base.keys(), ...one.keys(), ...other.keys()]);
  for (const name of [...names].sort()) {
    const [old, left, right] = [base.get(name), one.get(name), other.get(name)];
    let value: T | undefined;
    if (left === right || right === old) {
      value = left;
    } else if (left === old) {
      value = right;
    } else {
      conflicts.push([kind, name]);
      value = old;
    }
    if (value !== undefined) merged.set(name, value);
  }
  return merged;
}

/** Return the merged plan, the conflicts, and who lost their seat. */
export function merge(
  base: Plan,
  one: Plan,
  other: Plan,
): { plan: Plan; conflicts: Conflict[]; unseated: Unseated[] } {
  const conflicts: Conflict[] = [];
  const unseated: Unseated[] = [];
  const plan = new Plan(
    mergeValues("table", base.tables, one.tables, other.tables, conflicts),
    mergeValues("guest", base.guests, one.guests, other.guests, conflicts),
  );
  for (const [guest, table] of plan.guests) {
    if (table !== null && !plan.tables.has(table)) {
      plan.guests.set(guest, null);
      unseated.push([guest, table]);
    }
  }
  for (const [table, seats] of plan.tables) {
    const isNew = (guest: string) => Number(base.guests.get(guest) !== table);
    // Newcomers go first, and of those the last by name.
    const crowd = plan.at(table).sort((a, b) => isNew(a) - isNew(b) || (a < b ? -1 : 1));
    for (const guest of crowd.slice(seats)) {
      plan.guests.set(guest, null);
      unseated.push([guest, table]);
    }
  }
  unseated.sort(([a], [b]) => (a < b ? -1 : 1));
  return { plan, conflicts, unseated };
}
