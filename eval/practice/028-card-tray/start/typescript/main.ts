/** Keep a volunteer's place in a tray of index cards. */

import { readFileSync } from "node:fs";

type Key = ["down" | "up" | "first" | "last" | "tick" | "read"] | ["click", card: number];

interface Session {
  cards: number;
  done: number[];
  keys: Key[];
}

class Tray {
  focus = 1;
  private readonly cards: number;
  /** Position 0 is unused. */
  private readonly ticked: boolean[];

  constructor(cards: number, done: number[]) {
    this.cards = cards;
    this.ticked = new Array<boolean>(cards + 1).fill(false);
    for (const card of done) this.ticked[card] = true;
  }

  get done(): number {
    return this.ticked.filter(Boolean).length;
  }

  /** Carry out one command that doesn't read anything out. */
  press(key: Key): void {
    switch (key[0]) {
      case "down":
        this.focus = Math.min(this.focus + 1, this.cards);
        break;
      case "up":
        this.focus = Math.max(this.focus - 1, 1);
        break;
      case "first":
        this.focus = 1;
        break;
      case "last":
        this.focus = this.cards;
        break;
      case "click":
        this.focus = key[1];
        break;
      case "tick":
        this.ticked[this.focus] = !this.ticked[this.focus];
        break;
    }
  }
}

/** Return what was read out and how many cards are ticked at the end. */
function solve({ cards, done, keys }: Session): { read: number[]; done: number } {
  const tray = new Tray(cards, done);
  const read: number[] = [];
  for (const key of keys) {
    if (key[0] === "read") read.push(tray.focus);
    else tray.press(key);
  }
  return { read, done: tray.done };
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
