// A function that tests, reads and assigns a top-level `let` and, between
// the test and the read, calls a closure where it is written: the call
// runs that closure alone, which does not call the function (another
// closure of the script, which no call runs between, does).
let g: string | number = "a";
function f(n: number): number {
  const again = (): number => f(0);
  if (n === 0) {
    g = 5;
    return again === again ? 0 : 1;
  }
  if (typeof g === "string") {
    const one = ((): number => 1)();
    return g.length + one;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
