// result: 3
// A rest parameter of `Parameters<F>` (INT-072, D-456) spread into a call
// of `F` through its bound, of a closure of a rest parameter (I-392): the
// bound's rest parameter takes the closure, which gets the arguments in
// its rest.
// A function of fixed parameters there is rejected since PRF-018 (row
// `rest-and-overrides`, O-35(b), D-918): a function type of a rest
// parameter is satisfied only by a function of as many declared
// parameters, the last a rest too.
function call<F extends (...a: number[]) => number>(fn: F, ...args: Parameters<F>): number {
  return fn(...args);
}
function main(): number {
  return call((...a: number[]): number => {
    let s = 0;
    for (const x of a) {
      s += x;
    }
    return s;
  }, 1, 2);
}
