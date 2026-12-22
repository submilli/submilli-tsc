// A read after a `??` condition that a later loop's condition governs.
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(a: number | null, b: boolean): number {
  let s = 0;
  if (a ?? b) {
    s = 1;
  }
  let i = 0;
  while (a !== null && i < 2) {
    i = i + 1;
    s = s + a;
  }
  return s;
}
function main(): string {
  return String(f(null, true) + f(0, false) * 10 + f(3, true) * 100);
}
