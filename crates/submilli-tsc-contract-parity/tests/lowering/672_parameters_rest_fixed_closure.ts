// result: 3
// A rest parameter of `Parameters<F>` (INT-072, D-456) spread into a call
// of `F` through its bound, of a closure of fixed parameters (I-392): the
// bound's rest parameter takes the closure, whose adapter the back end
// does not convert (SUB-1828).
function call<F extends (...a: number[]) => number>(fn: F, ...args: Parameters<F>): number {
  return fn(...args);
}
function main(): number {
  return call((a: number, b: number): number => a + b, 1, 2);
}
