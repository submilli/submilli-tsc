// result: 9
// A path by a key that is a binding (`b[k]`, a parameter never assigned)
// with a call between its test and its read: TypeScript's flow walk
// does not follow the call, so `b[k]` keeps the narrowing to `number`, and
// the `??` on it is left out of the type, though JavaScript reads `null`.
// In `submilli` mode the read has the declared type (row
// `path-narrowing-across-calls`, O-136, PRF-025), so the `??` is
// kept and the script runs as JavaScript.
type Box = {
  v: number | null;
};
function clear(b: Box): void {
  b.v = null;
}
function f(b: Box, k: "v"): number {
  if (b[k] !== null) {
    clear(b);
    return (b[k] ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  return String(f({ v: 5 }, "v"));
}
