// result: 6
// An array at a type made of the prelude's `Iterable<T>` (INT-186), where
// TypeScript finds its `[Symbol.iterator]`: a loop over it runs, and a call of
// `iterator` through that type finds no member (I-1707).
function sum(xs: Iterator<number>): number {
  let total = 0;
  for (const x of xs) {
    total += x;
  }
  return total;
}
function main(): number {
  const picked: Pick<Iterable<number>, "iterator"> = [1, 2];
  let total = 0;
  for (const x of picked) {
    total += x;
  }
  return total + sum(picked.iterator());
}
