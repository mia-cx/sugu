/** Merge a seating plan that two people changed at the same time. */

import { readFileSync } from "node:fs";
import { type Conflict, merge, type Unseated } from "./merge.ts";
import { type Edit, Phone, Plan } from "./plan.ts";

interface Evening {
  tables: Record<string, number>;
  guests: Record<string, string | null>;
  phones: [Edit[], Edit[]];
}

interface Merged {
  problems: [number: number, problem: string][][];
  tables: Evening["tables"];
  guests: Evening["guests"];
  conflicts: Conflict[];
  unseated: Unseated[];
}

function solve(evening: Evening): Merged {
  const base = new Plan(Object.entries(evening.tables), Object.entries(evening.guests));
  const [one, other] = [new Phone(base), new Phone(base)];
  const problems = [one.make(evening.phones[0]), other.make(evening.phones[1])];
  const { plan, conflicts, unseated } = merge(base, one.plan, other.plan);
  return {
    problems,
    tables: Object.fromEntries(plan.tables),
    guests: Object.fromEntries(plan.guests),
    conflicts,
    unseated,
  };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
