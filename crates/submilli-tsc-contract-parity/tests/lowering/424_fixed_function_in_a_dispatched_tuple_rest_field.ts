// result: 0
// A dispatched field of a union of a function type whose rest parameter
// is a tuple's and one of fixed parameters (INT-044, D-316), holding the
// function of fixed parameters: the call is cast to the union's
// signature, of the tuple's rest, and JavaScript gives the function its
// arguments one by one.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type A = { kind: "a"; f: (...a: [number, number]) => number };
type B = { kind: "b"; f: (x: number, y: number) => number };
function call(v: A | B): number {
  return v.f(1, 2);
}
function main(): number {
  const b: B = { kind: "b", f: (x, y) => x + y * 10 };
  check(call(b) === 21, 1);
  return failed;
}
