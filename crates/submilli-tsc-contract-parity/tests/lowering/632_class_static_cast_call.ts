// result: 0
// A static method that reads `this`, called through a cast of its access
// to a type identical to its own (I-340, INT-069): JavaScript erases the
// cast and calls the method on the class it names, a subclass's copy.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  static s: number = 2;
  static m(): number {
    return this.s;
  }
  static add(n: number): number {
    return this.s + n;
  }
}
class D extends C {
  static s: number = 5;
}
class P {
  constructor(public v: number) {}
  get(): number {
    return this.v;
  }
}
function main(): number {
  check((C.m as () => number)() === 2, 1);
  check((D.m as () => number)() === 5, 2);
  check((<() => number>D.m)() === 5, 3);
  check((D.add as (n: number) => number)(1) === 6, 4);
  check(((C.m) as () => number)() === 2, 5);
  const p = new P(8);
  check((p.get as () => number)() === 8, 6);
  return failed;
}
