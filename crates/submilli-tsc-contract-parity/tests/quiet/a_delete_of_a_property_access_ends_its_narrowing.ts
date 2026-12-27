// result: 9
// A `delete` of `o.v` as a property access between the test of `o.v` and
// its read: the binder makes its flow node, an assignment of `undefined`
// (`getAssignedType`), so TypeScript types the read `undefined` (the other
// side of row `delete-element-narrowing`), and it runs as JavaScript.
type Box = { v?: number };
function f(o: Box): number {
  if (o.v !== undefined) {
    delete o.v;
    return (o.v ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  return String(f({ v: 5 }));
}
