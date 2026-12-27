// result: 9
// A `delete` of `o.v` by a constant key (`o[K]`, `K` of the type `"v"`)
// between the test of `o.v` and its read: no flow node either, as of any
// element access, so TypeScript keeps the narrowing to `number`.
// (Row `delete-element-narrowing` of docs/divergences.md §7: since PRF-034 both
// operands are kept and the property is read again, as in JavaScript.)
type Box = { v?: number };
const K = "v";
function f(o: Box): number {
  if (o.v !== undefined) {
    delete o[K];
    const read = o.v ?? 9;
    return read + 0;
  }
  return 0;
}
function main(): string {
  return String(f({ v: 5 }));
}
