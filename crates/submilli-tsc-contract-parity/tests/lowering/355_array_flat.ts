// result: 0
// `Array#flat`, generic in the prelude since SUB-2203 (INT-036): the
// depth a call leaves out is the declaration's default, the result is
// TypeScript's `FlatArray` of the receiver, which a script names too
// (I-147).
type Flat = FlatArray<number[][], 1>;
function one(xs: number[][]): Flat[] {
  return xs.flat();
}
function generic<T>(xs: T[][]): FlatArray<T[][], 1>[] {
  return xs.flat();
}
// (PRF-020, D-933: the bound is readonly, O-20 rejects the inferred
// `number[][]` at a mutable array. PRF-007: its elements are arrays of
// numbers, as row `flat-static-type` rejects a `flat` of elements that may
// hold an array at no array's type, `unknown`'s.)
function bounded<A extends readonly number[][]>(a: A): FlatArray<A, 1>[] {
  return a.flat();
}
function main(): number {
  const xs = [[1], [2, 3]];
  const deep = [[[1]], [[2, 3]]];
  if (xs.flat().join(",") !== "1,2,3") { return 1; }
  if (deep.flat().length !== 2) { return 2; }
  if (deep.flat(2).join(",") !== "1,2,3") { return 3; }
  if (deep.flat<number[][][], 1>().length !== 2) { return 4; }
  if (xs.flat(0).length !== 2) { return 5; }
  const fixed: readonly number[][] = xs;
  if (fixed.flat().length !== 3) { return 6; }
  const element: Flat = 3;
  if (one(xs).length + element !== 6) { return 7; }
  if (generic([["a"], ["b", "c"]]).join("") !== "abc") { return 8; }
  if (bounded([[1, 2], [3]]).length !== 3) { return 9; }
  return 0;
}
