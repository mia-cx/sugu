/** Decide which stamps can be reissued at the rain desk. */

import { readFileSync } from "node:fs";

interface Day {
  stamps: [serial: string, ride: string][];
  scans: [action: "board" | "finish" | "credit", serial: string][];
  closed: string[];
}

type State = "unused" | "aboard" | "finished" | "credited";

interface Rejected {
  scan: number;
  reason: "unknown" | "credited" | "order";
}

/** Return eligible serials in print order or the first rejected scan. */
function solve({ stamps, scans, closed }: Day): string[] | Rejected {
  const states = new Map<string, State>();
  for (const [serial] of stamps) states.set(serial, "unused");
  for (const [index, [action, serial]] of scans.entries()) {
    const before = states.get(serial);
    if (before === undefined) return { scan: index + 1, reason: "unknown" };
    if (before === "credited") return { scan: index + 1, reason: "credited" };
    if (action === "credit") {
      states.set(serial, "credited");
    } else if (action === "board" && before === "unused") {
      states.set(serial, "aboard");
    } else if (action === "finish" && before === "aboard") {
      states.set(serial, "finished");
    } else {
      return { scan: index + 1, reason: "order" };
    }
  }

  const closedRides = new Set(closed);
  return stamps
    .filter(([serial, ride]) => closedRides.has(ride) && states.get(serial) === "unused")
    .map(([serial]) => serial);
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
