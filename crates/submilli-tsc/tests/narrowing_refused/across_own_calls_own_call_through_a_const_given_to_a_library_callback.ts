// The row's program, passing a `const` that holds itself to the global
// scope's `forEach` (INT-027's Rust review, fix check).
// Row `narrowing-across-own-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives undefined.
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
