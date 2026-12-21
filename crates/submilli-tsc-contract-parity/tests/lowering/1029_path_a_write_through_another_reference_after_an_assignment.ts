// result: 9
// An assignment narrows `b.v` to `number`, and a write of `p.v` through
// an alias between it and the read undoes it: the flow walk does not
// match `p.v` to `b.v`, so the `??` on the read is left out of the type,
// though JavaScript reads `null`.
// In `submilli` mode the read has the declared type (row
// `path-narrowing-across-calls`, O-136, PRF-025), so the `??` is
// kept and the script runs as JavaScript.
type Box = {
  v: number | null;
};
function f(b: Box, p: Box): number {
  b.v = 5;
  p.v = null;
  return (b.v ?? 9) + 0;
}
function main(): string {
  const o: Box = { v: 1 };
  return String(f(o, o));
}
