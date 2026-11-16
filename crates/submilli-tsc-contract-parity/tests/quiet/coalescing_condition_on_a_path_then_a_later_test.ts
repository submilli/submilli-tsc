// A read of a path after a `??` condition on it that a later `!== null`
// test of the same path governs: that test narrows it whatever the `??`
// did (INT-030: the detector keys a reference by its variable and names).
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
