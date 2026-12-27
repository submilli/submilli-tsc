// result: 9
// A call between a test of `b.v` and its read writes the property through
// an alias: TypeScript keeps the narrowing to `number`, so the `??` on it
// is left out of the type, though JavaScript reads `null`. The read keeps
// TypeScript's type (row `path-narrowing-across-calls`, O-136, PRF-034),
// and the `??` its right operand, so the script runs as JavaScript.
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
