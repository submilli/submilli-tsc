// result: 9
// sites: 17
// An assignment narrows `b.v` to `number`, and a call between it and the
// read writes `null` through an alias: TypeScript's flow walk does not
// follow the call, so the `??` on the read is left out of the type,
// though JavaScript reads `null`.
// Row `path-narrowing-across-calls` of docs/divergences.md §7: the back end runs it otherwise.
type Box = {
  v: number | null;
};
function clear(b: Box): void {
  b.v = null;
}
function f(b: Box): number {
  b.v = 5;
  clear(b);
  return (b.v ?? 9) + 0;
}
function main(): string {
  return String(f({ v: 1 }));
}
