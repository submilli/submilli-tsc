// result: 9
// A write of `q.p`, a prefix of the path `o.p.v`, through an alias of `o`,
// between the test of `o.p.v` and its read: the flow walk does not match
// `q.p` to `o.p`, so TypeScript keeps the narrowing to `number`, and the
// `??` on it is left out of the type, though JavaScript reads `null`.
// In `submilli` mode the read has the declared type (row
// `path-narrowing-across-calls`, O-136, PRF-025), so the `??` is
// kept and the script runs as JavaScript.
type Inner = {
  v: number | null;
};
type Outer = {
  p: Inner;
};
function f(o: Outer, q: Outer): number {
  if (o.p.v !== null) {
    q.p = { v: null };
    return (o.p.v ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  const b: Outer = { p: { v: 5 } };
  return String(f(b, b));
}
