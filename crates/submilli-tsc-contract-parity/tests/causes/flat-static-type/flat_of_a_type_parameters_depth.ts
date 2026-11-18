// result: undefined
// sites: 9
// The depth is typed by a type parameter: the call of `flat` is typed
// `FlatArray<number[][], D>[]`, which the caller's `-1` makes one array
// level deeper than the copy JavaScript gives.
// Row `flat-static-type` of docs/divergences.md §7: the back end runs it otherwise.
function flatten<D extends number>(xs: number[][], d: D): FlatArray<number[][], D>[] {
  // (TypeScript knows no depth here: the caller gives it.)
  return xs.flat(d);
}
function main(): string {
  const xs: number[][] = [[1, 2], [3]];
  const ys: number[][][] = flatten(xs, -1);
  const row: number[][] = ys[0];
  // (JavaScript: `2`, a number, whose `length` is `undefined`.)
  const cell: number[] = row[1];
  return String(cell.length);
}
