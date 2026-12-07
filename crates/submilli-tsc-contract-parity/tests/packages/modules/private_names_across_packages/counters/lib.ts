export class Counter {
  #count = 0;
  static #made = 0;
  accessor step = 1;
  constructor() {
    Counter.#made = Counter.#made + 1;
  }
  #bump(by: number): number {
    this.#count = this.#count + by;
    return this.#count;
  }
  tick(): number {
    return this.#bump(this.step);
  }
  get count(): number {
    return this.#count;
  }
  static made(): number {
    return Counter.#made;
  }
  static owns(o: object): boolean {
    return #count in o;
  }
}
