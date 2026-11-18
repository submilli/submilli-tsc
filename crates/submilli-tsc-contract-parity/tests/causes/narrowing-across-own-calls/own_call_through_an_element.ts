// result: undefined
// sites: 15
// The row's program, calling itself through an element of an array that
// holds it: a call of a value that no name gives (INT-021).
// Row `narrowing-across-own-calls` of docs/divergences.md §7: the back end runs it otherwise.
let g: string | number = "a";
function f(n: number): number {
  const fs: ((n: number) => number)[] = [f];
  if (n === 0) {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    fs[0](0);
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
