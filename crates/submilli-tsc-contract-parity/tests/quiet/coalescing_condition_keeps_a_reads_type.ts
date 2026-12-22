// A read in a `??` condition's branch whose type is the one the variable had
// before the `??` (the initializer narrowed it): the `??` narrows it to
// nothing new.
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(): number {
  const x: string | null = "ab";
  if (x ?? false) {
    return x.length;
  }
  return 0;
}
function main(): string {
  return String(f());
}
