// result: undefined
// sites: 14
// The row's program, calling itself through the global scope's `forEach`,
// which it passes itself to.
// Row `narrowing-across-own-calls` of docs/divergences.md §7: the back end runs it otherwise.
let g: string | number = "a";
function f(s: string): number {
  if (s === "go") {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    "go".split(",").forEach(f);
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f("x"));
}
