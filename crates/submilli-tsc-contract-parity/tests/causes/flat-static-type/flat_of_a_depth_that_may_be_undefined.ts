// result: undefined
// sites: 12
// The depth passed may be `undefined`: TypeScript types the call by the
// depth's type without it, `0`, a copy of the array, and JavaScript
// flattens one level where the value is `undefined`.
// Row `flat-static-type` of docs/divergences.md §7: the back end runs it otherwise.
function pick(n: number): 0 | undefined {
  return n > 0 ? 0 : undefined;
}
function main(): string {
  const xs: number[][] = [[1, 2], [3]];
  const ys = xs.flat(pick(0));
  // (JavaScript: `1`, a number, whose `length` is `undefined`.)
  const row = ys[0];
  return String(row.length);
}
