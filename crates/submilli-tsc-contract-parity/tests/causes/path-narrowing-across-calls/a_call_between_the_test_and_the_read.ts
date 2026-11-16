// result: 9
// sites: 16
// A call between a test of `b.v` and its read writes the property
// through an alias: TypeScript keeps the narrowing to `number`, so the
// `??` on it is left out of the type, though JavaScript reads `null`.
// Row `path-narrowing-across-calls` of docs/divergences.md §7: the back end runs it otherwise.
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
