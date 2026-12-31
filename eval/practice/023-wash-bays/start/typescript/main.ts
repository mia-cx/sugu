/** Replay the control desk's event list, including gaps between commands. */

import { readFileSync } from "node:fs";
import { type Config, type Event, type Report, Yard } from "./yard.ts";

interface Input extends Config {
  until: number;
  events: Event[];
}

/** Keep the original order of external commands at each tick. */
function batches(events: Event[]): [tick: number, events: Event[]][] {
  return [...Map.groupBy(events, ([tick]) => tick)];
}

/** Report the yard immediately after the final tick's dispatch. */
function solve(value: Input): Report {
  const yard = new Yard(value);
  const requests = batches(value.events);
  while (true) {
    const due = yard.deadlines();
    if (requests.length > 0) due.push(requests[0][0]);
    if (due.length === 0) break;

    const tick = Math.min(...due);
    if (tick > value.until) break;
    yard.tick = tick;
    yard.complete();
    if (requests.length > 0 && requests[0][0] === tick) {
      const [, events] = requests.shift()!;
      for (const event of events) yard.handle(event);
    }
    yard.dispatch();
  }

  return yard.report();
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
