// A `??` in a branch of `? :`, which is no condition (only `? :`'s own
// condition is).
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(a: number | null, c: boolean): number {
  const v = c ? (a ?? 1) : 0;
  a = 5;
  return a + v;
}
function main(): string {
  return String(f(null, true) + f(2, false));
}
