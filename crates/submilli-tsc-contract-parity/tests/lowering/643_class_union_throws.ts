// throws: RangeError: b fails
// console: 1
// console: 26
// A failing run through a dispatch by class (INT-065): the receiver and
// the arguments run once, in JavaScript's order, then the method of the
// value's class, which throws.
let log = 0;
class A {
  m(n: number): number {
    return n + 1;
  }
}
class B {
  m(n: number): number {
    throw new RangeError("b fails");
  }
}
function pick(i: number): A | B {
  log = log * 10 + 2;
  return i === 0 ? new A() : new B();
}
function arg(n: number): number {
  log = log * 10 + 6;
  return n;
}
function main(): number {
  console.log(String(pick(0).m(arg(0))));
  console.log(String(log));
  return pick(1).m(arg(5));
}
