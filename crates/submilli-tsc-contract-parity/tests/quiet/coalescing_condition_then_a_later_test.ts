// A read after a `??` condition that a later `!== null` test governs: that
// test narrows it whatever the `??` did.
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(p: string | null, q: string | null): number {
  let r = 0;
  if (p !== null) {
    r = p.length;
  }
  if (p ?? q) {
    r = r + 1;
  }
  if (p !== null) {
    r = r + p.length;
  }
  return r;
}
function main(): string {
  return String(f("ab", null));
}
