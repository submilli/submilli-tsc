// result: 3
// A closure of a tuple's rest parameter passed where a function of a rest
// parameter of `T` is taken, `T` the tuple of the arguments (INT-050):
// the call packs the arguments into the closure's tuple.
// A function of fixed parameters there is rejected since PRF-018 (row
// `rest-and-overrides`, O-35(b), D-918): a function type of a rest
// parameter is satisfied only by a function of as many declared
// parameters, the last a rest too.
function call<T extends unknown[]>(f: (...args: T) => number, ...args: T): number {
  return f(...args);
}
function main(): number {
  return call((...xs: [number, string]): number => xs[0] + xs[1].length, 1, "ab");
}
