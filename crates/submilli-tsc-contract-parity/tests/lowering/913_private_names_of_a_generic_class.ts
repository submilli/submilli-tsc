// result: 0
// console: 6 true
// Private names of a generic class (INT-130): a field of the type
// parameter, a generic private method, another instance's field.
class Box<T> {
  #v: T;
  constructor(v: T) { this.#v = v; }
  get(): T { return this.#v; }
  #map<U>(f: (t: T) => U): U { return f(this.#v); }
  map<U>(f: (t: T) => U): Box<U> { return new Box(this.#map(f)); }
  same(o: Box<T>): boolean { return o.#v === this.#v; }
}
function main(): number { const b = new Box(2).map((n) => String(n * 3)); console.log(b.get(), new Box(1).same(new Box(1))); return 0; }
