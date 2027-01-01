// result: 9 1 1
// A `super(…)` that is a `for` loop's initializer or its incrementor
// (INT-446, I-330, SUB-2489, row `super-in-for-head`), which the back end's
// rule of a derived constructor counts since `submilli-engine` 0.6.8.
let built = 0;
class A {
  v: number = 1;
  constructor() { built++; }
}
class First extends A {
  constructor() {
    for (super(); false; ) {}
    this.v = 9;
  }
}
class Last extends A {
  constructor() {
    let i = 0;
    for (; i < 1; super()) { i++; }
  }
}
function main(): string {
  const first = new First().v;
  built = 0;
  const last = new Last().v;
  return `${first} ${last} ${built}`;
}
