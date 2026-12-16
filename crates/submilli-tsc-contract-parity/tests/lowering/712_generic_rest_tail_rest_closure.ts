// result: 0
// The tail of the arguments after a tuple's spread (INT-081, I-250,
// D-479) into a rest parameter `T` instantiated with a tuple, of a closure
// of as many parameters, the last a rest of the tuple: the call packs the
// tail into the closure's rest.
// A function of fixed parameters there is rejected since PRF-018 (row
// `rest-and-overrides`, O-35(b), D-918): a function type of a rest
// parameter is satisfied only by a function of as many declared
// parameters, the last a rest too.
function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {
  const pair: [number, number] = [1, 2];
  return f(...pair, ...xs);
}
function main(): number {
  return h<[number, number]>((a: number, b: number, ...ys: [number, number]) => a + b + ys[0] + ys[1], [5, 6]) === 14 ? 0 : 1;
}
