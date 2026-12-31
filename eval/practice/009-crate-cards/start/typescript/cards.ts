/** Plan moves against the cards as they stand at the start of a command. */

/** The entire packing slip stays out of the register. */
export class Rejected extends Error {}

export type Crate = [name: string, capacity: number, objects: string[]];
export type Move = [source: string, target: string, items: string[]];
export type CardRow = [name: string, contents: string[], seal: string | null];

export interface Card {
  readonly capacity: number;
  readonly contents: string[];
  readonly seal: string | null;
}

function display(name: string, card: Card): CardRow {
  return [name, card.contents, card.seal];
}

export class Change {
  readonly before: Map<string, Card>;
  readonly after: Map<string, Card>;

  constructor(before: Map<string, Card>, after: Map<string, Card>) {
    this.before = before;
    this.after = after;
  }

  /** Serial numbers can pass between crates. Track both ends of a change. */
  resources(): Set<string> {
    const keys = new Set<string>();
    for (const name of this.before.keys()) keys.add(`crate ${name}`);
    for (const cards of [this.before, this.after]) {
      for (const { seal } of cards.values()) {
        if (seal !== null) keys.add(`seal ${seal}`);
      }
    }
    return keys;
  }

  /** Return the new crate only if the object moved. */
  destination(item: string): string | null {
    for (const [name, card] of this.after) {
      if (card.contents.includes(item) && !this.before.get(name)!.contents.includes(item)) {
        return name;
      }
    }
    return null;
  }
}

export class Register {
  readonly cards = new Map<string, Card>();
  readonly origin = new Map<string, string>();

  constructor(crates: Crate[]) {
    for (const [name, capacity, contents] of crates) {
      this.cards.set(name, { capacity, contents, seal: null });
      for (const item of contents) this.origin.set(item, name);
    }
  }

  update(cards: Map<string, Card>): void {
    for (const [name, card] of cards) this.cards.set(name, card);
  }

  display(): CardRow[] {
    return [...this.cards.keys()].sort().map((name) => display(name, this.cards.get(name)!));
  }

  private lookup(name: string): Card {
    const card = this.cards.get(name);
    if (!card) throw new Rejected("crate");
    return card;
  }

  fasten(name: string, serial: string): Change {
    const card = this.lookup(name);
    if (card.seal !== null) throw new Rejected("sealed");
    if (card.contents.length === 0) throw new Rejected("empty");
    for (const other of this.cards.values()) {
      if (other.seal === serial) throw new Rejected("used");
    }
    return new Change(new Map([[name, card]]), new Map([[name, { ...card, seal: serial }]]));
  }

  open(name: string, serial: string): Change {
    const card = this.lookup(name);
    if (card.seal !== serial) throw new Rejected("seal");
    return new Change(new Map([[name, card]]), new Map([[name, { ...card, seal: null }]]));
  }

  /** Validate all rows against the same snapshot, then check final loads. */
  pack(moves: Move[]): Change {
    const touched = new Map<string, Card>();
    const incoming = new Map<string, string[]>();
    const moved = new Set<string>();
    for (const [source, target, items] of moves) {
      const start = this.lookup(source);
      const end = this.lookup(target);
      if (source === target) throw new Rejected("same");
      if (start.seal !== null || end.seal !== null) throw new Rejected("sealed");
      touched.set(source, start);
      touched.set(target, end);
      const arrivals = incoming.get(target) ?? [];
      incoming.set(target, arrivals);
      for (const item of items) {
        if (moved.has(item)) throw new Rejected("twice");
        if (!start.contents.includes(item)) throw new Rejected("object");
        moved.add(item);
        arrivals.push(item);
      }
    }

    const after = new Map<string, Card>();
    for (const [name, card] of touched) {
      const kept = card.contents.filter((item) => !moved.has(item));
      const contents = [...kept, ...(incoming.get(name) ?? [])];
      if (contents.length > card.capacity) throw new Rejected("full");
      after.set(name, { ...card, contents });
    }
    return new Change(touched, after);
  }
}
