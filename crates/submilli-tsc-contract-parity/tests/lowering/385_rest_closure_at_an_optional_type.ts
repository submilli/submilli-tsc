// result: 0
// A closure of a rest parameter held at a function type of an optional
// one (TypeScript takes `(x, ...r) => …` for `(x, y?) => …`): a call that
// leaves the optional argument out passes `undefined` for it, keeping the
// written arguments in `authored_arguments` (INT-037), and JavaScript
// gives the closure the written ones alone: its rest array is empty.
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
type B = (x: number, ...r: (number | undefined)[]) => number;
function viaUnion(f: A | B): number {
  return f(1);
}
function main(): number {
  const rest: B = (x, ...r) => r.length;
  check(viaUnion(rest) === 0, 1);
  const h: A = rest;
  check(h(1) === 0, 2);
  check(h(1, 2) === 1, 3);
  return failed;
}
