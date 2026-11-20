// result: 0
// A function of fixed parameters held at a function type with a rest
// parameter (TypeScript lets `(x, y?) => …` stand for `(x, ...ys) => …`):
// a call packs its arguments by the type, as TypeScript reads it, and
// JavaScript gives the function its arguments one by one (INT-037). Also
// through a union's signature, which has the rest parameter of one member.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type A = (x: number, y?: number) => number;
type B = (x: number, ...ys: number[]) => number;
function call(f: A | B): number {
  return f(1, 2, 3);
}
function main(): number {
  const a: A = (x, y) => (y === undefined ? x : x + y);
  const b: B = (x, ...ys) => x + ys.length;
  const held: B = a;
  check(held(1, 2, 3) === 3, 1);
  check(held(1) === 1, 2);
  check(call(a) === 3, 3);
  check(call(b) === 3, 4);
  return failed;
}
