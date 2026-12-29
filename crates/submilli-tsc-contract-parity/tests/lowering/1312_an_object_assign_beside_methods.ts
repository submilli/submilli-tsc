// result: 3 3 / 6 5 / 9 1 / 7 / 4 undefined / 2
// Calls of `Object.assign` that write no method of their target's type (row
// `method-write-by-call`, O-595): fields, a field of a function type, a source
// type without the method, an instance whose methods are its class's, and a
// new object.
class Counter {
  count = 0;
  step: () => number = () => 1;
  constructor(init: Partial<Omit<Counter, "next">> = {}) {
    Object.assign(this, init);
  }
  next(): number {
    this.count += this.step();
    return this.count;
  }
}
interface Named {
  name: string;
  greet(): string;
}
function main(): string {
  const a = new Counter({ count: 2 });
  const first = `${a.next()} ${a.count}`;
  Object.assign(a, { step: () => 3 });
  const second = `${a.next()} ${a.step() + 2}`;
  const b = new Counter({ count: 8 });
  Object.assign(a, b);
  const third = `${a.next()} ${a.step()}`;
  const made = Object.assign({ x: 3 }, { m: () => 4 });
  const part = Object.assign({} as Partial<Named>, { name: "abcd" });
  const held = { x: 1, m: () => 1 };
  Object.assign(held, { m: () => 2 });
  return [
    first,
    second,
    third,
    made.x + made.m(),
    `${part.name.length} ${part.greet}`,
    held.m(),
  ].join(" / ");
}
