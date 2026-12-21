// The row's program, calling itself in a closure written as the argument
// of a generic method of the global scope, `map` (INT-036).
// Row `narrowing-across-own-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives NaN.
let g: string | number = "a";
function f(n: number): number {
  if (n === 0) {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    const seen = [0].map((k) => {
      return f(k);
    });
    return g.length + seen.length - 1;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
