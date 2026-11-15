// result: undefined
// sites: 16
// The row's program, calling itself through a function it passes itself to.
// Row `narrowing-across-own-calls` of docs/divergences.md §7: the back end runs it otherwise.
let g: string | number = "a";
function call(k: (n: number) => number): number {
  return k(0);
}
function f(n: number): number {
  if (n === 0) {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    call(f);
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
