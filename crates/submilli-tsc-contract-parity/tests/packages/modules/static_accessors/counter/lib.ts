export class Counter {
  static #count: number = 0;

  /** How many. */
  static get count(): number {
    return Counter.#count;
  }

  static set count(value: number) {
    Counter.#count = value;
  }

  static get doubled(): number {
    return Counter.#count * 2;
  }

  static accessor label: string = "c";

  // A getter whose function's default name a static method takes: the
  // getter's is renamed apart (D-425).
  static get f(): number {
    return 1;
  }

  static "f#<get>"(): number {
    return 2;
  }
}
