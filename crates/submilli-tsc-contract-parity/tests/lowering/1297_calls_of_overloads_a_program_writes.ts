// result: 0
// Calls of a value of an intersection of function types that the program
// writes (I-249), of fewer arguments than its overload's parameters and of
// elements of its rest parameter: beside an interface's call signature,
// where the one function type is its view, and of two function types, which
// a call views at its own arguments (INT-125, D-1398).

let failed = 0;

function check(id: number, holds: boolean): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}

interface OfText {
  (x: string): number;
}
type Exact = (x: number) => number;
type Optional = (x: number, y?: number) => number;
type Rest = (x: number, ...y: number[]) => number;
type Counted = ((x: string, y?: number) => number) & ((x: number, y?: number) => number);

function exact(f: Exact & OfText): number {
  return f(1);
}

function optional(f: Optional & OfText): string {
  return `${f(1)},${f(1, 2)}`;
}

function rest(f: Rest & OfText, more: number[]): string {
  return `${f(1)},${f(1, 2, 3)},${f(1, ...more)}`;
}

function written(f: ((x: number, ...y: number[]) => number) & OfText): number {
  return f(1, 2, 3);
}

function field(of: { f: ((x: number, y?: number) => number) & OfText }): number {
  return of.f(1);
}

function main(): string {
  const sum = (x: number | string, ...y: (number | undefined)[]): number =>
    typeof x === "string" ? 0 : y.reduce<number>((a, b) => a + (b ?? 0), x);
  const count = (x: number | string, ...y: (number | undefined)[]): number => y.length;
  check(1, exact(sum) === 1);
  check(2, optional(sum) === "1,3");
  check(3, rest(sum, [4, 5]) === "1,6,10" && rest(count, []) === "0,2,0");
  check(4, written(count) === 2);
  check(5, field({ f: sum }) === 1);
  const counted: Counted = (...xs: unknown[]): number => xs.length;
  check(6, `${counted("a")}${counted(1)}${counted("a", 2)}` === "112");
  return String(failed);
}
