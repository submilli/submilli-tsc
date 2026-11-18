// result: undefined
// sites: 10
// `flat(-1)` flattens nothing, as `flat(0)`: JavaScript gives a copy of
// the array. TypeScript's `FlatArray<A, -1>` is `A` itself, so the call
// is typed one array level deeper than that copy, and a read through it
// is typed an array where the value is a number.
// Row `flat-static-type` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  const xs: number[][] = [[1, 2], [3]];
  const ys: number[][][] = xs.flat(-1);
  const row: number[][] = ys[0];
  // (JavaScript: `2`, a number, whose `length` is `undefined`.)
  const cell: number[] = row[1];
  return String(cell.length);
}
