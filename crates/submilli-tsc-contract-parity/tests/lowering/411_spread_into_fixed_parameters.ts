// result: 0
// A spread argument at a fixed parameter's position (INT-044, row
// `call-spread`): every argument is an element of one array, evaluated
// once and in order (`tuple_call_spread_sources`), each fixed parameter
// the read of its position (`call_spread_index_reads`: one past the end
// gives `undefined`, which an optional parameter holds and a defaulted one
// replaces by its default), and a rest parameter the elements from its
// position on. A tuple's spread, an array's into optional parameters (as
// TypeScript allows), an array literal's (a tuple in a spread), through a
// function, a closure, a function value, a method and a generic function.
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
function pair(): [number, number] {
  log += "p";
  return [1, 2];
}
function two(a: number, b: string): string {
  return String(a) + b;
}
function opt(a?: number, b?: number): number {
  return (a === undefined ? 100 : a) + (b === undefined ? 1000 : b);
}
function def(a: number, b: number = 7): number {
  return a * b;
}
function three(a: number, b?: number, c?: number): number {
  return a + (b ?? 0) * 10 + (c ?? 0) * 100;
}
function tail(a: number, b: number, ...r: number[]): number {
  return a + b * 10 + r.length * 100;
}
function pick<T>(a: T, b?: T): T {
  return b === undefined ? a : b;
}
function main(): number {
  const t: [number, string] = [1, "x"];
  check(two(...t) === "1x", 1);
  const u: [number] = [2];
  check(two(...u, "y") === "2y", 2);
  const xs: number[] = [5];
  check(opt(...xs) === 1005, 3);
  check(opt(...[]) === 1100, 4);
  check(opt(1, ...xs) === 6, 5);
  check(def(...[3]) === 21, 6);
  check(def(...[3, 2]) === 6, 7);
  check(tail(...[1, 2, 3, 4]) === 221, 8);
  check(tail(1, ...[2], ...[3]) === 121, 9);
  const g = (a: number, b?: number): number => a - (b ?? 10);
  check(g(...[5]) === -5, 10);
  const held: (a: number, b: string) => string = two;
  check(held(...t) === "1x", 11);
  check("abcd".slice(...[1, 3]) === "bc", 12);
  check(pick(...["c"]) === "c" && pick(...["c", "d"]) === "d", 13);
  log = "";
  check(three(...pair(), note("x")) === 121 && log === "px", 14);
  log = "";
  check(three(note("ab"), ...pair()) === 212 && log === "abp", 15);
  log = "";
  const o = { f: (a: number, b?: number): number => a + (b ?? 9) };
  check(o.f(...pair()) === 3 && log === "p", 16);
  check(String(...[5]) === "5", 17);
  check([1, 2, 3].indexOf(...[2]) === 1, 18);
  return failed;
}
