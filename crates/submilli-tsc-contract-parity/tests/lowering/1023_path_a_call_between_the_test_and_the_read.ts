// result: 9
// A call between a test of `b.v` and its read writes the property
// through an alias: TypeScript keeps the narrowing to `number`, so the
// `??` on it is left out of the type, though JavaScript reads `null`.
// In `submilli` mode the read has the declared type (row
// `path-narrowing-across-calls`, O-136, PRF-025), so the `??` is
// kept and the script runs as JavaScript.
type Box = {
  v: number | null;
};
function clear(b: Box): void {
  b.v = null;
}
function f(b: Box): number {
  if (b.v !== null) {
    clear(b);
    return (b.v ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  return String(f({ v: 5 }));
}
