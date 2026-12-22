// A read of a path after a `??` condition on it that a later `!== null`
// test of the same path governs: that test narrows it whatever the `??`
// did (INT-030: the detector keys a reference by its variable and names).
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
type Holder = {
  p: string | null;
  q: string | null;
};
function f(h: Holder): number {
  let r = 0;
  if (h.p ?? h.q) {
    r = r + 1;
  }
  if (h.p !== null) {
    r = r + h.p.length;
  }
  return r;
}
function main(): string {
  return String(f({ p: "ab", q: null }) + f({ p: null, q: "c" }) * 10);
}
