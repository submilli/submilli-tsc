// result: 0
// A rest parameter typed through an alias of an array (INT-044): a call
// packs the arguments into the array the alias names, of a function, a
// closure and a call through a function type of such a rest parameter.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type A = number[];
type R = readonly string[];
function n(...xs: A): number {
  return xs.length;
}
function s(...xs: R): string {
  return xs.join("");
}
function through(h: (...xs: A) => number): number {
  return h(1, 2) + h(...[3]);
}
function main(): number {
  check(n(1, 2, 3) === 3, 1);
  check(n(...[1, 2], 3) === 3, 2);
  check(n() === 0, 3);
  check(s("a", ...["b", "c"]) === "abc", 4);
  const c = (...xs: A): number => xs.length * 2;
  check(c(1) === 2, 5);
  check(through(n) === 3, 6);
  check(through(c) === 6, 7);
  return failed;
}
