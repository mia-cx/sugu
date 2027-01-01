/** Score a recorded race, including trial rounds that never took place. */

import { readFileSync } from "node:fs";
import { type Award, type Bell, Course } from "./course.ts";

const STROKES = [1, 2, 3, 4];
const REST = 0;

interface RaceSheet {
  crews: number;
  currents: [square: number, push: number][];
  bells: Bell[];
  events: [action: "try" | "row", strokes: number[]][];
}

type Problem = "over" | "crew" | "card" | "spent";

interface Round {
  land: number[];
  bells: Award[];
}

interface Report {
  results: (Round | Problem)[];
  crews: [position: number, coins: number, hand: number[]][];
  marker: number;
  winners: number[];
}

class Crew {
  position = 0;
  coins = 0;
  private readonly spent = new Set<number>();

  accepts(stroke: number): boolean {
    return !this.spent.has(stroke);
  }

  play(stroke: number, landing: number): void {
    this.position = landing;
    if (stroke === REST) this.spent.clear();
    else this.spent.add(stroke);
  }

  hand(): number[] {
    return STROKES.filter((stroke) => this.accepts(stroke));
  }
}

class Race {
  private readonly crews: Crew[];
  private readonly course: Course;
  private readonly finish: number;
  private marker = 0;
  private over = false;

  constructor({ crews, currents, bells }: RaceSheet) {
    this.crews = Array.from({ length: crews }, () => new Crew());
    this.course = new Course(currents, bells);
    this.finish = bells[bells.length - 1][0];
  }

  /** Check the entire play before any crew spends a card. */
  private problem(strokes: number[]): Problem | null {
    if (this.over) return "over";
    if (strokes.length !== this.crews.length) return "crew";
    if (strokes.some((stroke) => stroke !== REST && !STROKES.includes(stroke))) return "card";
    if (this.crews.some((crew, seat) => !crew.accepts(strokes[seat]))) return "spent";
    return null;
  }

  /** Trials and scored rounds get exactly the same calculation. */
  private plan(strokes: number[]): Round {
    const starts = this.crews.map((crew) => crew.position);
    const land = this.course.advance(starts, strokes);
    return { land, bells: this.course.awards(land, this.marker) };
  }

  /** Only a successful row changes the table. */
  private commit(strokes: number[], { land, bells }: Round): void {
    for (const [seat, crew] of this.crews.entries()) {
      crew.play(strokes[seat], land[seat]);
      for (const [, shares] of bells) crew.coins += shares[seat];
    }
    this.course.remove(bells);
    this.marker = (this.marker + 1) % this.crews.length;
    this.over = Math.max(...land) >= this.finish;
  }

  event(action: "try" | "row", strokes: number[]): Round | Problem {
    const problem = this.problem(strokes);
    if (problem) return problem;
    const round = this.plan(strokes);
    if (action === "row") this.commit(strokes, round);
    return round;
  }

  /** Award joint wins when both coins and final position agree. */
  private winners(): number[] {
    if (!this.over) return [];
    const [best] = this.crews.toSorted((a, b) => b.coins - a.coins || b.position - a.position);
    return this.crews.flatMap(({ coins, position }, seat) =>
      coins === best.coins && position === best.position ? [seat + 1] : [],
    );
  }

  report(results: Report["results"]): Report {
    return {
      results,
      crews: this.crews.map((crew) => [crew.position, crew.coins, crew.hand()]),
      marker: this.marker + 1,
      winners: this.winners(),
    };
  }
}

/** Replay the event sheet and return the final state of the race. */
function solve(sheet: RaceSheet): Report {
  const race = new Race(sheet);
  const results = sheet.events.map(([action, strokes]) => race.event(action, strokes));
  return race.report(results);
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
