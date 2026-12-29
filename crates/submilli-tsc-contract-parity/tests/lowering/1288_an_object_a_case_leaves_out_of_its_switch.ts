// result: 0
// A `case` that is an object of another type than the `switch`'s own, equal
// to it: TypeScript leaves the object out of the clause, and here it stays
// (row `switch-equality-overlap`, O-585; I-954).
type P = { a: number };
type Q = { b: number };
function f(x: P | undefined, y: Q | undefined): number {
  switch (x) {
    case y:
      return x === undefined ? 1 : 0;
  }
  return 2;
}
function main(): number {
  const o = { a: 1, b: 2 };
  return f(o, o);
}
