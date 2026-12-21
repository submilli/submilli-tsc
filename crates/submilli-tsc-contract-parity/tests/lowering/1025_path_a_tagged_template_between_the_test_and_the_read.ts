// result: 9
// A path with a tagged template between its test and its read (INT-045:
// the call of its tag, which clears the path): TypeScript's flow walk
// does not follow the call, so `b.v` keeps the narrowing to `number`, and
// the `??` on it is left out of the type, though JavaScript reads `null`.
// In `submilli` mode the read has the declared type (row
// `path-narrowing-across-calls`, O-136, PRF-025), so the `??` is
// kept and the script runs as JavaScript.
type Box = {
  v: number | null;
};
function clear(s: readonly string[], b: Box): void {
  b.v = null;
}
function f(b: Box): number {
  if (b.v !== null) {
    clear`${b}`;
    return (b.v ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  return String(f({ v: 5 }));
}
