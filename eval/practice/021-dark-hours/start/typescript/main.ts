/** The desk has one booking per request and can quote alternatives. */

import { readFileSync } from "node:fs";
import { minute, NIGHT, type Prices, Tariff } from "./pricing.ts";

type Action = "quote" | "book" | "extend" | "return";
type Rejection = "time" | "closed" | "booked" | "unbooked" | "short" | "late";

interface Session extends Prices {
  start: string;
  commands: [action: Action, end: string][];
}

class Booking {
  private readonly start: number;
  private end: number | null = null;
  private readonly tariff: Tariff;
  private paid = 0;
  private closed = false;

  constructor(start: number, tariff: Tariff) {
    this.start = start;
    this.tariff = tariff;
  }

  private quote(end: number): number {
    return this.tariff.charge(this.start, end);
  }

  private reserve(end: number): number | Rejection {
    if (this.end !== null) return "booked";
    this.end = end;
    this.paid = this.tariff.charge(this.start, end);
    return this.paid;
  }

  private extend(booked: number, end: number): number | Rejection {
    if (end <= booked) return "short";
    const total = this.tariff.charge(this.start, end);
    const extra = total - this.paid;
    this.end = end;
    this.paid = total;
    return extra;
  }

  private release(booked: number, end: number): number | Rejection {
    if (end > booked) return "late";
    const final = this.tariff.charge(this.start, end);
    this.closed = true;
    return this.paid - final;
  }

  run(action: Action, clock: string): number | Rejection {
    const end = minute(clock);
    if (end > NIGHT || end < this.start) return "time";
    if (action === "quote") return this.quote(end);
    if (this.closed) return "closed";
    if (action === "book") return this.reserve(end);
    if (this.end === null) return "unbooked";
    if (action === "extend") return this.extend(this.end, end);
    return this.release(this.end, end);
  }
}

/** Return one price, additional charge, refund or rejection per request. */
function solve(session: Session): (number | Rejection)[] {
  const booking = new Booking(minute(session.start), new Tariff(session));
  return session.commands.map(([action, end]) => booking.run(action, end));
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
