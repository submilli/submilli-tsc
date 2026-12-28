// result: 7
// A built-in iterator read from a record of the prelude's `Iterable<T>`
// (INT-186): the back end's test of the value read asks for the member
// `iterator`, which an iterator's object does not have (I-1706).
function main(): number {
  const byKey: Record<string, Iterable<number>> = {
    a: [3].values(),
    b: new Set([4]).values(),
  };
  let total = 0;
  for (const x of [...byKey["a"], ...byKey["b"]]) {
    total += x;
  }
  return total;
}
