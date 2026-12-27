// result: 0
// A spread argument of a call of a union's method (INT-044): of objects'
// members, and dispatched by the receiver's value (INT-030, a string's or
// an array's `slice`), where the spread's value is held where JavaScript
// evaluates it and each group's method takes the positions its parameters
// have (a string's `trim` none of them, a tuple's rest every one); an
// array spread is copied where it is held.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type A = { kind: "a"; f(x: number, y?: number): number };
type B = { kind: "b"; f(x: number): number };
let log = "";
function pair(): [number, number?] {
  log += "p";
  return [2, 3];
}
function call(v: A | B): number {
  return v.f(...pair());
}
type O = { trim(x?: number, y?: number): string };
function trim(v: string | O, t: [number]): string {
  return v.trim(...t) + "|" + v.trim(1);
}
function cut(v: string | number[], t: [number, number?]): number {
  log += "c";
  return v.slice(...t).length;
}
function written(v: string | number[], t: [number]): number {
  return v.slice(...t, (t[0] = 3)).length;
}
type C = { concat(...xs: string[]): string };
function cat(v: string | C, xs: string[]): string {
  return v.concat(...xs, String(xs.push("Z")));
}
type S = { slice(...a: [number?]): string };
function sliced(v: string | S, t: [number, number]): string {
  return v.slice(1, 3) + v.slice(...t);
}
function main(): number {
  const a: A = { kind: "a", f: (x, y) => x + (y ?? 10) };
  const b: B = { kind: "b", f: (x) => x * 10 };
  log = "";
  check(call(a) === 5 && log === "p", 1);
  log = "";
  check(call(b) === 20 && log === "p", 2);
  const xs = [1, 2];
  const both: ((...n: number[]) => number) | ((a: number, b?: number) => number) = (...n: number[]) => n.length;
  check(both(...xs) === 2, 3);
  log = "";
  check(cut("abcd", [1]) === 3 && cut([1, 2, 3], [0, 2]) === 2 && log === "cc", 4);
  const o: O = { trim: (x, y) => String(x) + String(y) };
  check(trim(" a ", [1]) === "a|a" && trim(o, [2]) === "2undefined|1undefined", 5);
  // The spread's elements are the array's where the spread is: an
  // argument after it that writes the array writes none of them.
  check(written("abcdef", [1]) === 2 && written([1, 2, 3, 4, 5, 6], [1]) === 2, 6);
  const c: C = { concat: (...xs) => xs.join("+") };
  check(cat("a", ["b"]) === "ab2" && cat(c, ["c"]) === "c+2", 7);
  // A group's rest parameter of a tuple's type takes every argument the
  // union's signature passes, as JavaScript passes them.
  const s: S = { slice: (...a) => String(a.length) };
  check(sliced("abcd", [1, 3]) === "bcbc" && sliced(s, [1, 3]) === "22", 8);
  return failed;
}
