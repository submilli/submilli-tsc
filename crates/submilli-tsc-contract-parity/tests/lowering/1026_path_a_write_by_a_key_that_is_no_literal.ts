// result: 9
// A write by a key that is no literal (`q[k]`, here `q.v`) between the
// test of `o.v` and its read: the flow walk matches no property to the
// key, so TypeScript keeps the narrowing to `number`, and the `??` on it
// is left out of the type, though JavaScript reads `null`.
// In `submilli` mode the read has the declared type (row
// `path-narrowing-across-calls`, O-136, PRF-025), so the `??` is
// kept and the script runs as JavaScript.
type Pair = {
  v: number | null;
  w: number | null;
};
function g(o: Pair, q: Pair, k: "v" | "w"): number {
  if (o.v !== null) {
    q[k] = null;
    return (o.v ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  const c: Pair = { v: 5, w: 1 };
  return String(g(c, c, "v"));
}
