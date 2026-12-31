/** Which frame hangs where, with everything needed to take changes back. */

/** A command that can't be done. */
export class Problem extends Error {}

export type Hives = Record<string, number[]>;

interface Spot {
  hive: string;
  index: number;
}

/** A spot is null for a frame that hangs nowhere. */
interface Change {
  frame: number;
  before: Spot | null;
  after: Spot | null;
}

/** Hives, the finished steps, and the changes of inspections that are still open. */
export class Ledger {
  private readonly hives: Map<string, number[]>;
  private readonly room: number;
  private nextNumber: number;
  private readonly done: Change[][] = [];
  private undone: Change[][] = [];
  private readonly inspections: Change[][] = [];

  constructor(hives: Hives, room: number) {
    this.hives = new Map(Object.entries(hives));
    this.room = room;
    this.nextNumber = Math.max(0, ...Object.values(hives).flat()) + 1;
  }

  // Changing frames

  private find(frame: number): Spot {
    for (const [hive, frames] of this.hives) {
      const index = frames.indexOf(frame);
      if (index !== -1) return { hive, index };
    }
    throw new Problem("no such frame");
  }

  private checkSpot(hive: string, place: number, moving?: number): Spot {
    const frames = this.hives.get(hive);
    if (!frames) throw new Problem("no such hive");
    const others = frames.filter((frame) => frame !== moving).length;
    if (others >= this.room) throw new Problem("hive full");
    if (place < 1 || place > others + 1) throw new Problem("no such place");
    return { hive, index: place - 1 };
  }

  add(hive: string, place: number): number {
    const frame = this.nextNumber;
    this.change({ frame, before: null, after: this.checkSpot(hive, place) });
    return frame;
  }

  move(frame: number, hive: string, place: number): void {
    this.change({ frame, before: this.find(frame), after: this.checkSpot(hive, place, frame) });
  }

  melt(frame: number): void {
    this.change({ frame, before: this.find(frame), after: null });
  }

  private change(change: Change): void {
    const { before, after } = change;
    if (before?.hive === after?.hive && before?.index === after?.index) return;
    this.apply(change);
    this.undone = [];
    const inspection = this.inspections.at(-1);
    if (inspection) {
      inspection.push(change);
    } else {
      this.done.push([change]);
    }
  }

  private apply({ frame, before, after }: Change): void {
    if (before) {
      this.hives.get(before.hive)!.splice(before.index, 1);
    } else {
      this.nextNumber = Math.max(this.nextNumber, frame + 1);
    }
    if (after) this.hives.get(after.hive)!.splice(after.index, 0, frame);
  }

  private revert({ frame, before }: Change): void {
    for (const frames of this.hives.values()) {
      const index = frames.indexOf(frame);
      if (index !== -1) frames.splice(index, 1);
    }
    if (before) {
      this.hives.get(before.hive)!.splice(before.index, 0, frame);
    } else {
      this.nextNumber = Math.min(this.nextNumber, frame);
    }
  }

  // Steps and inspections

  open(): void {
    this.inspections.push([]);
  }

  private endInspection(): Change[] {
    const changes = this.inspections.pop();
    if (!changes) throw new Problem("no inspection");
    return changes;
  }

  close(): void {
    const changes = this.endInspection();
    const outer = this.inspections.at(-1);
    if (outer) {
      outer.push(...changes);
    } else if (changes.length > 0) {
      this.done.push(changes);
    }
  }

  abandon(): void {
    for (const change of this.endInspection()) this.revert(change);
  }

  undo(): void {
    if (this.inspections.length > 0) throw new Problem("inspection open");
    const step = this.done.pop();
    if (!step) throw new Problem("nothing to undo");
    for (const change of step.toReversed()) this.revert(change);
    this.undone.push(step);
  }

  redo(): void {
    if (this.inspections.length > 0) throw new Problem("inspection open");
    const step = this.undone.pop();
    if (!step) throw new Problem("nothing to redo");
    for (const change of step) this.apply(change);
    this.done.push(step);
  }

  show(): Hives {
    return Object.fromEntries([...this.hives].map(([name, frames]) => [name, [...frames]]));
  }
}
