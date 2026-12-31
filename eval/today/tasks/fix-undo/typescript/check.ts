import { History } from "./history.ts";
import { Pixels } from "./pixels.ts";

const tile = (red: number) => new Pixels({ width: 2, height: 1 }, [red, 0, 0, 255]);

function paint(steps: History, tiles: Pixels[], red: number): void {
  const before = tiles[0]!;
  tiles[0] = tile(red);
  steps.record({ tile: 0, before });
}

function show(steps: History, tiles: Pixels[]): void {
  for (const value of [tiles[0]!.read(1, 0, 0), steps.canUndo, steps.canRedo, steps.storedPixels]) {
    console.log(String(value));
  }
}

function exercise(limit: number, edits: number): void {
  const steps = new History(limit);
  const tiles = [tile(0), tile(9)];
  for (let edit = 1; edit <= edits; edit++) paint(steps, tiles, edit * 10);
  show(steps, tiles);
  for (let times = 0; times < edits; times++) {
    steps.undo(tiles);
    show(steps, tiles);
  }
  steps.redo(tiles);
  show(steps, tiles);
  paint(steps, tiles, 77);
  show(steps, tiles);
}

exercise(3, 4);
exercise(3, 7);
exercise(1, 2);
exercise(5, 2);
