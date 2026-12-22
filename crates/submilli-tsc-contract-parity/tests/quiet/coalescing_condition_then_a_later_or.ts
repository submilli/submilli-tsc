// A read after a `??` condition that the left operand of a later `||`
// governs.
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(a: number | null, b: boolean): number {
  let s = 0;
  if (a ?? b) {
    s = 1;
  }
  return a === null || a > s ? 1 : 0;
}
function main(): string {
  return String(f(null, true) + f(0, false) * 10 + f(3, true) * 100);
}
