// The row's program, calling itself through the global scope's `forEach`,
// which it passes itself to.
// Row `narrowing-across-own-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives undefined.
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
