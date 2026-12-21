// The row's program, calling itself through a function it passes itself to.
// Row `narrowing-across-own-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives undefined.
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
