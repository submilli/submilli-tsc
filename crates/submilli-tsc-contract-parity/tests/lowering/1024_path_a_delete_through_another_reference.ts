// result: 9
// A `delete` of `p.v` through an alias of `o`, with no call between the
// test of `o.v` and its read: a `delete` is a write of the property it
// removes, which the flow walk does not match to `o.v` (INT-035), so
// TypeScript keeps the narrowing to `number`.
// In `submilli` mode the read has the declared type (row
// `path-narrowing-across-calls`, O-136, PRF-025), so the `??` is
// kept and the script runs as JavaScript.
type Box = { v?: number };
function f(o: Box, p: Box): number {
  if (o.v !== undefined) {
    delete p.v;
    return (o.v ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  const b: Box = { v: 5 };
  return String(f(b, b));
}
