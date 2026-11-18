// result: undefined
// sites: 9
// The depth's type argument is written and no depth is passed:
// TypeScript types the call by the written `0`, a copy of the array, and
// JavaScript flattens one level, the default.
// Row `flat-static-type` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  const xs: number[][] = [[1, 2], [3]];
  const ys: number[][] = xs.flat<number[][], 0>();
  // (JavaScript: `1`, a number, whose `length` is `undefined`.)
  const row: number[] = ys[0];
  return String(row.length);
}
