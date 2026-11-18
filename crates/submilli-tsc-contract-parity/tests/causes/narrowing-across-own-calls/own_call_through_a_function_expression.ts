// result: undefined
// sites: 18
// The row's program, calling itself through a function expression that an
// element of an array holds (INT-021).
// Row `narrowing-across-own-calls` of docs/divergences.md §7: the back end runs it otherwise.
let g: string | number = "a";
function f(n: number): number {
  const again = function (): number {
    return f(0);
  };
  const fs = [again];
  if (n === 0) {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    fs[0]();
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
