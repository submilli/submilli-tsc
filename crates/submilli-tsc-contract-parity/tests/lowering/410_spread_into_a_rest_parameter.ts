// result: 0
// A spread argument into a rest parameter (INT-044, row `call-spread`):
// the fixed parameters take the written arguments before it, and the rest
// parameter's array holds the others, each spread its value's elements
// (`call_spread_values`), on every call path: the script's function, a
// package's function and method (a generic interface's too), a closure, a
// nested function, a function value, a generic function. A spread of an
// iterable that is no array (a `Set`, a string) is
// collected into an array where it is, in the arguments' order.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
function note(s: string): number {
  log += s;
  return s.length;
}
function list(): number[] {
  log += "l";
  return [3, 4];
}
function sum(first: number, ...rest: number[]): number {
  return rest.reduce((total, x) => total + x, first) + rest.length * 1000;
}
function first<T>(...xs: T[]): T {
  return xs[0];
}
function main(): number {
  const xs = [1, 2, 3];
  check(sum(10, ...xs) === 3016, 1);
  check(sum(10, ...xs, 4, ...[5]) === 5025, 2);
  check(sum(10, ...[]) === 10, 3);
  check(Math.max(...xs) === 3, 4);
  check(Math.max(...xs, 7, ...[2]) === 7, 5);
  const ys: number[] = [];
  ys.push(...xs);
  ys.push(...new Set([4, 5]), 6);
  check(ys.length === 6 && ys[3] === 4 && ys[5] === 6, 6);
  check(sum(0, ..."abc".split("").map((c) => c.length)) === 3003, 7);
  const chars: string[] = [];
  chars.push(..."hi");
  check(chars.join("-") === "h-i", 8);
  const join = (sep: string, ...parts: string[]): string => parts.join(sep);
  check(join("+", ...["a", "b"], "c") === "a+b+c", 10);
  function count(...ns: number[]): number {
    return ns.length;
  }
  check(count(...xs, ...xs) === 6, 11);
  const held: (a: number, ...r: number[]) => number = sum;
  check(held(0, ...xs) === 3006, 12);
  check(first(...["z"], "y") === "z", 13);
  check(first("w", ...["v"]) === "w", 14);
  log = "";
  check(sum(note("ab"), ...list(), note("c"), ...list()) === 5017 && log === "ablcl", 15);
  return failed;
}
