// result: 0
// console: B ctor 1
// console: D ctor 1 2
// console: B ctor 5
// console: B ctor 0
// Inheritance (INT-063): a subclass of a script's class with fields,
// parameter properties and a constructor that calls `super(...)`; the
// subclass's fields run after `super(...)` returns; inherited fields,
// methods and accessors read and called through the subclass; overrides
// dispatched through the base's type; an implicit constructor that
// takes its base's parameters; `instanceof` of both classes.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class B {
  x: number;
  log: string[] = [];
  constructor(x: number) {
    this.x = x;
    console.log("B ctor " + x);
  }
  describe(): string {
    return "B" + this.x;
  }
  twice(): number {
    return this.x * 2;
  }
  get doubled(): number {
    return this.x * 2;
  }
  set doubled(v: number) {
    this.x = v / 2;
  }
}
class D extends B {
  y: number = this.x + 10;
  constructor(x: number, public z: number) {
    super(x);
    console.log("D ctor " + x + " " + z);
  }
  describe(): string {
    return "D" + this.x + "," + this.y + "," + this.z;
  }
}
class E extends B {}
function name(b: B): string {
  return b.describe();
}
function main(): number {
  const d = new D(1, 2);
  check(d.x === 1, 1);
  check(d.y === 11, 2);
  check(d.z === 2, 3);
  check(d.twice() === 2, 4);
  check(d.describe() === "D1,11,2", 5);
  check(name(d) === "D1,11,2", 6);
  const b: B = d;
  check(b.describe() === "D1,11,2", 7);
  check(d.doubled === 2, 8);
  d.doubled = 8;
  check(d.x === 4 && b.x === 4, 9);
  d.x = 7;
  check(b.twice() === 14, 10);
  const e = new E(5);
  check(e.x === 5 && e.describe() === "B5", 11);
  check(d instanceof D && d instanceof B && !(e instanceof D), 12);
  const bs: B[] = [d, e, new B(0)];
  check(bs.map((v) => v.describe()).join(";") === "D7,11,2;B5;B0", 13);
  d.log.push("a");
  check(d.log.length === 1 && e.log.length === 0, 14);
  return failed;
}
