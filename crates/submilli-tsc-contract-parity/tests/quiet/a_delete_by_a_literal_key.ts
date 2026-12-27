// result: 9
// A `delete` of `o.v` by a literal key between the test of `o.v` and its
// read: the binder makes no flow node of a `delete` whose operand is an
// element access, so TypeScript keeps the narrowing to `number`, and the
// `??` on it is left out of the type, though JavaScript reads `undefined`.
// (Row `delete-element-narrowing` of docs/divergences.md §7: since PRF-034 both
// operands are kept and the property is read again, as in JavaScript.)
type Box = { v?: number };
function f(o: Box): number {
  if (o.v !== undefined) {
    delete o["v"];
    return (o.v ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  return String(f({ v: 5 }));
}
