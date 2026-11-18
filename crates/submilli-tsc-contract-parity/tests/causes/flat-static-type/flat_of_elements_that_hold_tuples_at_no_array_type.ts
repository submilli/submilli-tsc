// result: NaN
// sites: 14
// The elements' type is an object type that a tuple is a value of (its
// one member is a tuple's `length`): TypeScript keeps each element as it
// is typed, and JavaScript flattens the tuples, so a number is read at
// the elements' type.
// Row `flat-static-type` of docs/divergences.md §7: the back end runs it otherwise.
interface Pair {
  length: 2;
}
function main(): string {
  const p: [number, number] = [1, 2];
  const xs: Pair[] = [p, p];
  const ys = xs.flat();
  const first = ys[0];
  // (JavaScript: `1`, a number, whose `length` is `undefined`.)
  return String(Math.max(first.length, 0));
}
