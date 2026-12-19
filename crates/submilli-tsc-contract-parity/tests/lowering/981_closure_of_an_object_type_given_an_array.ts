// result: 0
// I-229, I-673 (INT-142, D-789): a closure whose parameter is of an object
// type with `length`, or of a type parameter bounded by one, given an array
// reads the array's `length`: the object type's test holds the arrays
// TypeScript relates to it.
function main(): number {
  let failures = 0;
  // (PRF-020, D-933: `length` is readonly, O-22 rejects a string at a
  // writable `length`.)
  const f = (x: { readonly length: number }): number => x.length;
  if (f([1, 2]) !== 2) failures++;
  const g = <T extends { readonly length: number }>(x: T): number => x.length;
  if (g([3, 4]) !== 2) failures++;
  if (f("abc") !== 3 || g("de") !== 2) failures++;
  return failures;
}
