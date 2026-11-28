// result: 0
// A member of a union of classes' instances by a key whose values are
// numbers, or numbers and names (INT-089, I-445): the member of the
// number's name, read by class.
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
  0 = "a0";
  1 = "a1";
  1.5 = "a.5";
  x = 1;
}
class B {
  0 = "b0";
  1 = "b1";
  1.5 = "b.5";
  x = 2;
}
function byParameter<K extends 0>(u: A | B, k: K): string {
  return u[k];
}
function byNumbers(u: A | B, k: 0 | 1): string {
  return u[k];
}
function byMixed(u: A | B, k: 0 | "x"): string | number {
  return u[k];
}
function byName(u: A | B, k: 0 | "0"): string {
  return u[k];
}
function byFraction<K extends 1.5>(u: A | B, k: K): string {
  return u[k];
}
class C {
  0(): string {
    return "c0";
  }
  1 = (): string => "c1";
}
class D {
  0(): string {
    return "d0";
  }
  1 = (): string => "d1";
}
function called(u: C | D, k: 0 | 1): string {
  return u[k]();
}
function calledByParameter<K extends 0>(u: C | D, k: K): string {
  return u[k]();
}
function main(): number {
  check(byParameter(new A(), 0) === "a0", 1);
  check(byParameter(new B(), 0) === "b0", 2);
  check(byNumbers(new B(), 1) === "b1", 3);
  check(byNumbers(new A(), 0) === "a0", 4);
  check(byMixed(new A(), 0) === "a0", 5);
  check(byMixed(new B(), "x") === 2, 6);
  check(byName(new A(), "0") === "a0", 7);
  check(byName(new B(), 0) === "b0", 8);
  check(byFraction(new A(), 1.5) === "a.5", 9);
  check(byFraction(new B(), 1.5) === "b.5", 10);
  check(called(new C(), 0) === "c0", 11);
  check(called(new D(), 1) === "d1", 12);
  check(called(new C(), 1) === "c1", 13);
  check(calledByParameter(new D(), 0) === "d0", 14);
  return failed;
}
