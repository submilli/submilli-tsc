// A write of `o.p`, the path's own prefix, between the test of `o.p.v`
// and its read, and a write of another property through another
// reference: the flow walk ends the narrowing at the first (the `??`
// stays), and the second cannot change the path (the other side of row
// `path-narrowing-across-calls`, which the checker builds since PRF-025).
type Inner = {
  v: number | null;
  w: number;
};
type Outer = {
  p: Inner;
};
function f(o: Outer, q: Inner): number {
  if (o.p.v !== null) {
    o.p = { v: null, w: 0 };
    return (o.p.v ?? 9) + 0;
  }
  return 0;
}
function g(o: Outer, q: Inner): number {
  if (o.p.v !== null) {
    q.w = 4;
    return o.p.v + q.w;
  }
  return 0;
}
function main(): string {
  const b: Outer = { p: { v: 5, w: 1 } };
  return String(f(b, b.p) + g({ p: { v: 1, w: 0 } }, { v: null, w: 0 }));
}
