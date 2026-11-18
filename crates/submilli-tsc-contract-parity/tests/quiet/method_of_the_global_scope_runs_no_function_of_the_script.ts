// A function that tests, reads and assigns a top-level `let` and, between
// the test and the read, calls a method of the global scope with no
// callback: the call runs no function of the script (a closure of the
// script that calls the function is a value no call runs between).
let g: string | number = "a";
function f(n: number): number {
  const again = (): number => f(0);
  if (n === 0) {
    g = 5;
    return again === again ? 0 : 1;
  }
  if (typeof g === "string") {
    const text = "x".trim();
    return g.length + text.length;
  }
  return -1;
}
function main(): string {
  return String(f(1));
}
