// result: 0
// A `return` in a closure of a constructor is the closure's: an arrow's,
// a function expression's and an object literal method's, called in the
// constructor and kept on the instance (INT-024's review, round 2).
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
  x: number = 1;
  later: () => number;
  constructor(base: number) {
    const f = (n: number): number => {
      if (n > 0) {
        return n * 2;
      }
      return -1;
    };
    const g = function (): number {
      return 3;
    };
    const o = { m(): number { return 4; } };
    this.x = f(base) + g() + o.m();
    this.later = () => {
      return this.x + 1;
    };
  }
}
function main(): number {
  const c = new C(5);
  check(c.x === 17, 1);
  check(c.later() === 18, 2);
  check(new C(0).x === 6, 3);
  return failed;
}
