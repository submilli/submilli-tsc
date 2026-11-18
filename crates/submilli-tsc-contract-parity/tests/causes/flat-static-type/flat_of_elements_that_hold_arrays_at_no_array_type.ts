// result: undefined
// sites: 13
// The elements' type is no array type, and arrays are values of it:
// TypeScript keeps each element as it is typed, and JavaScript flattens
// the ones that are arrays, so a number is read at the elements' type.
// Row `flat-static-type` of docs/divergences.md §7: the back end runs it otherwise.
interface HasLength {
  length: number;
}
function main(): string {
  const xs: HasLength[] = [[1, 2], [3]];
  // (JavaScript: `[1, 2, 3]`.)
  const ys = xs.flat();
  const first = ys[0];
  // (JavaScript: `1`, a number, whose `length` is `undefined`.)
  return String(first.length);
}
