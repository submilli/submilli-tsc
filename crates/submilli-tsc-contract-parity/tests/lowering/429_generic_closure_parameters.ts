// result: 0
// Generic closures with optional, defaulted and rest parameters and a type
// guard (INT-038): a call through each binds the arguments by the
// closure's generic type, a rest parameter's array of its declared
// elements; a generic function expression and a nested generic function
// that call themselves by name; a generic closure passed where a plain
// function type is expected, instantiated there; the guard TypeScript
// infers, in both outcomes.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function apply(g: (x: number) => number): number {
  return g(12);
}
function main(): number {
  const all = <T>(...xs: T[]): number => xs.length;
  check(all(1, 2, 3) === 3, 1);
  check(all<string>() === 0, 2);
  const opt = <T>(x: T, y?: T): number => (y === undefined ? 1 : 2);
  check(opt(1) === 1 && opt(1, 2) === 2, 3);
  const d = <T>(x: T, n: number = 5): number => n;
  check(d("a") === 5 && d("a", 1) === 1, 4);
  const isText = <T>(x: T | string) => typeof x === "string";
  const v: string | number = failed === 0 ? "t" : 1;
  check(isText(v) ? v.length === 1 : false, 5);
  const w: string | number = failed === 0 ? 2 : "u";
  check(!isText(w), 6);
  const count = function self<T>(xs: T[], n: number): number {
    return n <= 0 ? xs.length : self(xs, n - 1);
  };
  check(count([1, 2], 3) === 2, 7);
  function depth<T>(x: T, n: number): number {
    return n <= 0 ? 0 : 1 + depth(x, n - 1);
  }
  check(depth("x", 4) === 4, 8);
  check(apply(<T>(x: T): T => x) === 12, 9);
  const rec = <T>(xs: T[], i: number): number => (i >= xs.length ? 0 : 1 + rec(xs, i + 1));
  check(rec(["a", "b", "c"], 0) === 3, 10);
  return failed;
}
