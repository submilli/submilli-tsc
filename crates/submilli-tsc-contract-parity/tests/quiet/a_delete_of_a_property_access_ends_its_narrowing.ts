// result: 9
// A `delete` of `o.v` as a property access between the test of `o.v` and
// its read: the binder makes its flow node, an assignment of `undefined`
// (`getAssignedType`), so the read is `undefined` and the `??` is kept:
// no detector fires (`delete-element-narrowing` takes no `delete` the
// flow walk matches), and it runs as JavaScript.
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
