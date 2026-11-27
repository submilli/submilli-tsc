// result: 0
// A dispatched call's generic function value at a member of a rest
// parameter's union of tuples (INT-085, D-507, I-418): converted where the
// dispatch holds it, at the element the arguments' member has there.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const id = <T,>(x: T): T => x;
class A {
  m(...xs: ["a", (x: number) => number] | ["b", (x: string) => string]): number {
    const [k, f] = xs;
    return k === "a" ? (f as (x: number) => number)(4) : 1;
  }
}
class B {
  m(...xs: ["a", (x: number) => number] | ["b", (x: string) => string]): number {
    return xs[0] === "b" ? 2 : 20;
  }
}
function call(o: A | B): number {
  return o.m("a", id) + o.m("b", id) * 100;
}
function main(): number {
  check(call(new A()) === 104, 1);
  check(call(new B()) === 220, 2);
  return failed;
}
