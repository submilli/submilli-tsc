/** What a shelf holds. */
export enum Kind {
  /** Books. */
  Books,
  /** Plates. */
  Plates,
}

/** A shelf's label. */
export type Label = { text: string };

/** A shelf of items. */
export class Shelf {
  /** How many items it holds. */
  count: number = 0;

  /** Puts one more item on the shelf. */
  put(): number {
    this.count = this.count + 1;
    return this.count;
  }

  /** A new empty shelf. */
  static empty(): Shelf {
    return new Shelf();
  }
}
