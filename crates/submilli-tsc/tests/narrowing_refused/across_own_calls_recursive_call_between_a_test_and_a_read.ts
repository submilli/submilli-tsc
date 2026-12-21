// A top-level `let` narrowed to a `string`, then a call of the reading function
// itself, which assigns it a number, then a member of it (INT-027's behavior
// review, round 1).
// Row `narrowing-across-own-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives undefined.
let g: string | number = "a";
function f(n: number): number {
  if (n === 0) {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    f(0);
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
