// result: 0
// `super` in a static member (INT-069, D-435): a base's static field
// written through it is the running class's own property (`=`, a compound
// and a logical assignment, `++`; the read of `super.s` is the base's),
// its own field where it declares one; a base's static accessor read and
// written through it is its getter and setter run on the running class;
// `super.m()` runs the base's method on it; each through a copy for a
// subclass that runs the member.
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
  static s: number = 1;
  static n: number | undefined = undefined;
  static v: number = 0;
  static get p(): number {
    return this.v + 100;
  }
  static set p(x: number) {
    this.v = x;
  }
  static who(): number {
    return this.v;
  }
}
class B extends A {
  static w(x: number): void {
    super.s = x;
  }
  static bump(): number {
    super.s += 10;
    return this.s;
  }
  static inc(): number {
    super.s++;
    return this.s;
  }
  static fill(): number {
    super.n ??= 4;
    return B.n ?? -1;
  }
  static readP(): number {
    return super.p;
  }
  static writeP(x: number): void {
    super.p = x;
  }
  static callWho(): number {
    return super.who();
  }
}
class C extends B {}
class Own extends A {
  static s: number = 50;
  static w(): void {
    super.s = 60;
  }
}
function main(): number {
  check(B.s === 1 && C.s === 1, 1);
  C.w(5);
  check(A.s === 1 && B.s === 1 && C.s === 5, 2);
  B.w(3);
  check(A.s === 1 && B.s === 3 && C.s === 5, 3);
  // (`super.s` reads the base's property: `A.s`.)
  check(B.bump() === 11 && A.s === 1, 4);
  check(C.bump() === 11 && C.inc() === 2 && B.s === 11, 5);
  check(B.fill() === 4 && A.n === undefined, 6);
  check(B.readP() === 100, 7);
  C.writeP(7);
  check(C.v === 7 && B.v === 0 && A.v === 0, 8);
  check(C.readP() === 107 && C.callWho() === 7 && B.callWho() === 0, 9);
  Own.w();
  check(Own.s === 60 && A.s === 1, 10);
  return failed;
}
