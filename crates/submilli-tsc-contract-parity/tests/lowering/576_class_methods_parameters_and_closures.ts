// result: 0
// A class's methods with defaulted, optional and rest parameters, a
// constructor's optional parameter, a field that holds an arrow function
// reading `this`, a closure that a method returns, which reads `this` when
// it is called later, and a method of the `this` type (INT-024, D-414).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Calc {
  f: (x: number) => number = (x) => x + this.base;
  base = 10;
  constructor(base?: number) { if (base !== undefined) { this.base = base; } }
  add(a: number, b: number = 1, ...rest: number[]): number { let s = a + b; for (const r of rest) { s += r; } return s; }
  opt(a?: number): number { return a === undefined ? -1 : a; }
  makeAdder(): (n: number) => number { return (n) => n + this.base; }
  self(): this { return this; }
}
function main(): number {
  const c = new Calc();
  check(c.f(1) === 11, 1);
  check(c.add(1) === 2 && c.add(1, 2) === 3 && c.add(1, 2, 3, 4) === 10, 2);
  check(c.opt() === -1 && c.opt(5) === 5, 3);
  const adder = c.makeAdder();
  c.base = 100;
  check(adder(1) === 101, 4);
  check(c.self().self().base === 100, 5);
  const d = new Calc(3);
  check(d.f(1) === 4, 6);
  return failed;
}
