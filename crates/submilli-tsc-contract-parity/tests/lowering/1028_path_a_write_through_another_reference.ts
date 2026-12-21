// result: 9
// A write of `p.v` through an alias of `o`, with no call between the test
// of `o.v` and its read: the flow walk does not match `p.v` to `o.v`, so
// TypeScript keeps the narrowing to `number`, and the `??` on it is left
// out of the type, though JavaScript reads `null`.
// In `submilli` mode the read has the declared type (row
// `path-narrowing-across-calls`, O-136, PRF-025), so the `??` is
// kept and the script runs as JavaScript.
type Box = {
  v: number | null;
};
function f(o: Box, p: Box): number {
  if (o.v !== null) {
    p.v = null;
    return (o.v ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  const b: Box = { v: 5 };
  return String(f(b, b));
}
