// The row's program, calling itself through a `const` that holds it.
// Row `narrowing-across-own-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives undefined.
let g: string | number = "a";
function f(n: number): number {
  const self: (n: number) => number = f;
  if (n === 0) {
    g = 5;
    return 0;
  }
  if (typeof g === "string") {
    self(0);
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
