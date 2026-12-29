// result: 0
// A built-in array's method replaced (INT-030): the array's own property,
// which a later call calls in JavaScript. The back end gave a module that
// did not load until `fe70ef28`; since then the engine's rules rejected
// the write. An assignment of the method is rejected since PRF-024 (D-949,
// row `method-slot-write`); `Object.assign` writes the own property alike,
// which the back end threw at, and which the engine's rules reject since
// `e319ffe7` (SUB-2391, row `built-in-expando-property`, in the ledger).
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method; the engine's rules let it through, and the
// back end throws at it again.
function fake(...ns: number[]): number {
  return 99;
}
function main(): number {
  const xs = [1, 2];
  Object.assign(xs, { push: fake } as object);
  if (xs.push(3) !== 99) return 1;
  if (xs.length !== 2) return 2;
  return 0;
}
