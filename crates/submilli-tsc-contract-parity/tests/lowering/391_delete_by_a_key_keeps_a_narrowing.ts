// result: undefined
// `delete o["a"]` of a property TypeScript narrowed (INT-035): the binder
// makes no flow node of a `delete` whose operand is an element access, so
// the read after it keeps the narrowing to `number` (row
// `delete-element-narrowing`, `Proposed`), though the property is gone:
// `String` of the read gives JavaScript's `undefined`.
interface O {
  a?: number;
}
function f(o: O): string {
  if (o.a !== undefined) {
    delete o["a"];
    return String(o.a);
  }
  return "none";
}
function main(): string {
  return f({ a: 1 });
}
