// The row's program, calling itself in a closure written in parentheses
// as the argument of the global scope's `forEach` (INT-021).
// Row `narrowing-across-own-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives undefined.
let g: string | number = "a";
function f(n: number): number {
  if (n === 0) {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    [0].forEach(((k) => {
      f(k);
    }));
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
