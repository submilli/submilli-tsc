// result: 0
// A function of fixed parameters called through a type of a rest parameter,
// and the other way: the back end hands each its arguments as JavaScript does
// since `submilli-engine` 0.6.10 (SUB-1828, I-219). What the strict check
// takes of them (row `rest-and-overrides`) is the unions' dispatched fields, a
// cast, and a function of a rest parameter at a type of fixed ones.
let failures = 0;
function expect(got: string, wanted: string): void {
  if (got !== wanted) {
    console.log(`${got}, not ${wanted}`);
    failures++;
  }
}
type Fixed = { f: (x: number, y?: number) => string };
type Rest = { f: (x: number, ...r: number[]) => string };
function one(v: Fixed | Rest): string {
  return v.f(1);
}
function two(v: Fixed | Rest): string {
  return v.f(1, 2);
}
type Pair = { f: (x: number, y: number) => number };
type Packed = { f: (...a: [number, number]) => number };
function pair(v: Pair | Packed): number {
  return v.f(1, 2);
}
function count(...xs: unknown[]): number {
  return xs.length;
}
class Method {
  m(x: 1, y?: string): number {
    return 100 + x;
  }
}
class Property {
  m = (x: 1, y?: string): number => 101 + (y ?? "").length;
}
function through(u: Method | Property): number {
  return (u.m as (x: 1, ...y: string[]) => number)(1, "q", "zz");
}
class Counter {
  static of(x: number, ...r: number[]): string {
    return `${x}/${r.length}`;
  }
}
function main(): number {
  const fixed: Fixed = { f: (x, y) => `${x} ${y}` };
  const rest: Rest = { f: (x, ...r) => `${x} [${r.join()}]` };
  expect(`${one(fixed)} ${two(fixed)}`, "1 undefined 1 2");
  expect(`${one(rest)} ${two(rest)}`, "1 [] 1 [2]");
  const apart: Pair = { f: (x, y) => x + y * 10 };
  const packed: Packed = { f: (...a) => a[0] + a[1] * 10 };
  expect(`${pair(apart)} ${pair(packed)}`, "21 21");
  const counted: (a: string, b?: number) => number = count;
  expect(`${counted("a")} ${counted("a", 1)}`, "1 2");
  expect(`${through(new Method())} ${through(new Property())}`, "101 102");
  const sum: { f: (x?: number, y?: number) => number } = { f: (x, y) => (x ?? 9) + (y ?? 50) };
  const both = [1, 2];
  const none: number[] = [];
  const spread = (xs: number[]): number => (sum.f as (...a: number[]) => number)(...xs);
  expect(`${spread(both)} ${spread(none)} ${spread([4])}`, "3 59 54");
  const counter = Counter.of;
  expect(`${counter(1)} ${counter(1, 2, 3)}`, "1/0 1/2");
  return failures;
}
