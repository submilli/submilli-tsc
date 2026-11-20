// result: 0
// A spread argument of a `new` of a class or a constructor of the global
// scope and of a call of a value with a call signature (INT-044): bound
// by their positions as a function's are; an iterable's elements into
// optional parameters; a readonly tuple's; a package's parameter with a
// default left out by a spread.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function opt(a?: string, b?: string): string {
  return String(a) + String(b);
}
function main(): number {
  const e = new Error(...["boom"]);
  check(String(e) === "Error: boom", 1);
  const pairs: [string, number][] = [["a", 1]];
  const m = new Map<string, number>(...[pairs]);
  check(m.get("a") === 1, 2);
  const s = new Set(...[[1, 2, 2]]);
  check(s.size === 2, 3);
  check(String(...["x"]) === "x" && Number(...["4"]) === 4, 4);
  check(Boolean(...[0]) === false, 5);
  check(opt(..."ab") === "ab", 6);
  check(opt(..."a") === "aundefined", 7);
  check(opt(...new Set(["q"])) === "qundefined", 8);
  const u: number[] | string[] = [1, 2];
  const take = (...xs: (number | string)[]): number => xs.length;
  check(take(...u) === 2, 9);
  const r: readonly [number, number] = [1, 2];
  const two = (a: number, b: number): number => a + b;
  check(two(...r) === 3, 10);
  check((1.5).toFixed(...[]) === "2", 11);
  return failed;
}
