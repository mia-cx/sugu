/** Replay what somebody does in the message field. */

import { readFileSync } from "node:fs";
import { Field, type Look } from "./field.ts";

type Action =
  | ["type" | "paste", text: string]
  | ["mention", id: string, name: string]
  | ["back" | "delete" | "all" | "copy" | "cut" | "send" | "look"]
  | ["left" | "right" | "home" | "end" | "up" | "down", more: boolean]
  | ["click", row: number, column: number, more: boolean];

interface Session {
  columns: number;
  text: string;
  actions: Action[];
}

const KEEPS_COLUMN = new Set(["up", "down", "look", "copy"]);

function perform(field: Field, action: Action): string | Look | void {
  switch (action[0]) {
    case "type":
    case "paste":
      return field[action[0]](action[1]);
    case "mention":
      return field.mention(action[1], action[2]);
    case "click":
      return field.click(action[1], action[2], action[3]);
    case "left":
    case "right":
    case "home":
    case "end":
    case "up":
    case "down":
      return field[action[0]](action[1]);
    default:
      return field[action[0]]();
  }
}

function solve(session: Session): (string | Look)[] {
  const field = new Field(session.columns, session.text);
  const seen: (string | Look)[] = [];
  for (const action of session.actions) {
    if (!KEEPS_COLUMN.has(action[0])) field.goal = null;
    const result = perform(field, action);
    if (result !== undefined) seen.push(result);
  }
  return seen;
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
