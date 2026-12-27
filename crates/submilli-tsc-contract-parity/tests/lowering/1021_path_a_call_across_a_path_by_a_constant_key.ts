// result: 9
// A path by a constant key (`b[K]`, `const K = "v"`, which names the
// property `v`) with a call between its test and its read: TypeScript's
// flow walk does not follow the call, so `b[K]` keeps the narrowing to
// `number`, and the `??` on it is left out of the type, though JavaScript
// reads `null`. The read keeps TypeScript's type (row
// `path-narrowing-across-calls`, O-136, PRF-034), and the `??` its right
// operand, so the script runs as JavaScript.
type Box = {
  v: number | null;
};
const K = "v";
function clear(b: Box): void {
  b.v = null;
}
function f(b: Box): number {
  if (b[K] !== null) {
    clear(b);
    return (b[K] ?? 9) + 0;
  }
  return 0;
}
function main(): string {
  return String(f({ v: 5 }));
}
