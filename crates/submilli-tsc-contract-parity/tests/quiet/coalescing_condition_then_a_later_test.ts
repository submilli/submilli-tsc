// A read after a `??` condition that a later `!== null` test governs: that
// test narrows it whatever the `??` did.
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
