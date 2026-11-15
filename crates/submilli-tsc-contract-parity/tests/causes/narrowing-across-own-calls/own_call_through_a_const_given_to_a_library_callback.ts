// result: undefined
// sites: 15
// The row's program, passing a `const` that holds itself to the global
// scope's `forEach` (INT-027's Rust review, fix check).
// Row `narrowing-across-own-calls` of docs/divergences.md §7: the back end runs it otherwise.
let g: string | number = "a";
function f(s: string): number {
  const k: (s: string) => number = f;
  if (s === "go") {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    "go".split(",").forEach(k);
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f("x"));
}
