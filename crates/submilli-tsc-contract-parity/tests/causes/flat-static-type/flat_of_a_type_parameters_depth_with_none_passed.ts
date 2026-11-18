// result: undefined
// sites: 9
// The depth's type argument is a type parameter and no depth is passed:
// the caller's `0` types the call a copy of the array, and JavaScript
// flattens one level, the default. The bound holds `1`, and a caller may
// give any type of it.
// Row `flat-static-type` of docs/divergences.md §7: the back end runs it otherwise.
function once<D extends 0 | 1>(xs: number[][]): FlatArray<number[][], D>[] {
  return xs.flat<number[][], D>();
}
function main(): string {
  const xs: number[][] = [[1, 2], [3]];
  const ys: number[][] = once<0>(xs);
  // (JavaScript: `1`, a number, whose `length` is `undefined`.)
  const row: number[] = ys[0];
  return String(row.length);
}
