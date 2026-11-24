// result: 0
// `super(…)` and `super.m(…)` of a spread tuple, of omitted optional
// and default parameters and of a rest (INT-063), and a static of a
// class of the global scope read through a subclass whose base extends
// the class that declares it (`isError` is `Error`'s, `F` extends
// `TypeError`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class A {
  s: number;
  constructor(a: number, b: number) {
    this.s = a + b;
  }
  m(a: number, b: number): number {
    return a + b;
  }
  n(a: number, b?: string, c: number = 3): number {
    return a + c + (b === undefined ? 0 : b.length);
  }
  r(a: number, ...rest: number[]): number {
    return a + rest.length;
  }
}
class B extends A {
  constructor(args: [number, number]) {
    super(...args);
  }
  m(a: number, b: number): number {
    const t: [number, number] = [a, b];
    return super.m(...t) * 10;
  }
  n(a: number, b?: string, c: number = 4): number {
    return super.n(a) * 100 + super.n(a, b) * 10 + c;
  }
  r(a: number, ...rest: number[]): number {
    return super.r(a) * 10 + super.r(a, 1, 2);
  }
}
class F extends TypeError {}
class G extends F {}
function main(): number {
  const b = new B([2, 3]);
  check(b.s === 5, 1);
  check(b.m(1, 2) === 30, 2);
  check(b.n(1) === 444, 3);
  check(b.n(1, "xy") === 464, 4);
  check(b.r(1) === 13, 5);
  check(F.isError(new G("g")) && !G.isError(1), 6);
  check(new G("q") instanceof TypeError, 7);
  return failed;
}
