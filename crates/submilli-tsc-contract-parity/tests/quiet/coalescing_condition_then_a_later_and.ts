// A read after a `??` condition that the left operand of a later `&&`
// governs.
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(a: number | null, b: boolean): boolean {
  let s = false;
  if (a ?? b) {
    s = true;
  }
  return a !== null && a > 0 && s;
}
function main(): string {
  return String((f(null, true) ? 1 : 0) + (f(0, false) ? 10 : 0) + (f(3, true) ? 100 : 0));
}
