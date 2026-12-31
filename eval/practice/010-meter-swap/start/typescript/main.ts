/** Water bills for the allotments. */

import { readFileSync } from "node:fs";

type Reading = [day: number, litres: number];

interface Plot {
  plot: string;
  digits: number;
  readings: Reading[];
}

interface Request {
  price: number;
  standing: number;
  plots: Plot[];
}

type Bill =
  | { plot: string; litres: number; pence: number }
  | { plot: string; problem: string };

function roundHalfUp(amount: number, unit: number): number {
  return Math.floor((2 * amount + unit) / (2 * unit));
}

/** Add up the use between readings. A lower reading means the meter went round. */
function litresUsed(readings: Reading[], digits: number): number {
  const round = 10 ** digits;
  let total = 0;
  for (let index = 1; index < readings.length; index++) {
    const [, before] = readings[index - 1];
    const [, after] = readings[index];
    total += (after - before + round) % round;
  }
  return total;
}

function bill({ plot, digits, readings }: Plot, price: number, standing: number): Bill {
  if (readings.length < 2) return { plot, problem: "not enough readings" };
  const litres = litresUsed(readings, digits);
  const days = readings[readings.length - 1][0] - readings[0][0];
  return { plot, litres, pence: roundHalfUp(litres * price, 1000) + days * standing };
}

function solve({ price, standing, plots }: Request): Bill[] {
  return plots.map((plot) => bill(plot, price, standing));
}

console.log(JSON.stringify(solve(JSON.parse(readFileSync(0, "utf8")))));
