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

function exercise(edits: number, undone: number, limit: number): void {
  const steps = new History(4);
  const tiles = [tile(0)];
  for (let edit = 1; edit <= edits; edit++) paint(steps, tiles, edit * 10);
  for (let time = 0; time < undone; time++) steps.undo(tiles);
  steps.setLimit(limit);
  show(steps, tiles);
  for (let edit = 6; edit < 9; edit++) paint(steps, tiles, edit * 10);
  show(steps, tiles);
  for (let time = 0; time < 6; time++) {
    steps.undo(tiles);
    show(steps, tiles);
  }
}

exercise(5, 0, 2);
exercise(4, 1, 6);
exercise(3, 2, 0);
exercise(0, 0, 3);
