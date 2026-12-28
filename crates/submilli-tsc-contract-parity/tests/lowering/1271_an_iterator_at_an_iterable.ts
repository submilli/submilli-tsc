// result: 6
// A built-in iterator at the prelude's `Iterable<T>` (I-818, INT-186): the
// iterators of TypeScript's library iterate themselves. The back end finds no
// `iterator` member on one in a `for…of` (I-1706).
function sum(xs: Iterable<number>): number {
  let total = 0;
  for (const x of xs) {
    total += x;
  }
  return total;
}
function main(): number {
  const m = new Map<string, number>([["a", 3]]);
  const entries: Iterable<[string, number | string]> = m.entries();
  let total = sum([1, 2].values());
  for (const [, v] of entries) {
    total += Number(v);
  }
  return total;
}
