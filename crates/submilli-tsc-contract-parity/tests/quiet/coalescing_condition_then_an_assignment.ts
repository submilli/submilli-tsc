// A read after a `??` condition and an assignment of the variable: the read
// takes the assigned type, which no flow condition of the `??` reaches.
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(p: number | null): number {
  if (p ?? false) {
    return 1;
  }
  p = 5;
  return p + 1;
}
function main(): string {
  return String(f(0)).concat(String(f(null)), String(f(3)));
}
