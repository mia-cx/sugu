import type { Pixels } from "./pixels.ts";

/** One tile as it was before an edit. */
export interface Change {
  readonly tile: number;
  readonly before: Pixels;
}

/** Undo and redo steps for one document. */
export class History {
  readonly #done: Change[] = [];
  #undone: Change[] = [];
  readonly #limit: number;

  /** An empty history that keeps the latest `limit` changes. */
  constructor(limit = 100) {
    this.#limit = Math.max(limit, 1);
  }

  /** Records a change that was just made, and forgets every step that could be redone. */
  record(change: Change): void {
    this.#undone = [];
    this.#done.push(change);
    if (this.#done.length > this.#limit) this.#done.shift();
  }

  get canUndo(): boolean {
    return this.#done.length > 0;
  }

  get canRedo(): boolean {
    return this.#undone.length > 0;
  }

  /** Takes back the latest change. Does nothing when there is none. */
  undo(tiles: Pixels[]): void {
    const change = this.#done.pop();
    if (change) this.#undone.push(exchange(tiles, change));
  }

  /** Makes the latest undone change again. Does nothing when there is none. */
  redo(tiles: Pixels[]): void {
    const change = this.#undone.pop();
    if (change) this.#done.push(exchange(tiles, change));
  }

  /** How many pixels the recorded steps keep in memory. */
  get storedPixels(): number {
    const sizes = [...this.#done, ...this.#undone].map((c) => c.before.size);
    return sizes.reduce((total, size) => total + size.width * size.height, 0);
  }
}

// Installs the saved tile and returns a change that holds the one it replaced.
function exchange(tiles: Pixels[], change: Change): Change {
  const before = tiles[change.tile]!;
  tiles[change.tile] = change.before;
  return { tile: change.tile, before };
}
