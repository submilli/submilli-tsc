// result: 9null
// A static field's initializer runs where its class is evaluated, between
// the assignment `b.v = 5` and the read: it writes the property through
// another reference (`p`). TypeScript's flow walk does not see the
// initializer, so `b.v` keeps the narrowing to `number` and the `??` on it
// is left out of the type, though JavaScript reads `null`. In `submilli`
// mode the read has the declared type (row `path-narrowing-across-calls`,
// O-136, PRF-025), so the `??` is kept and the script runs as JavaScript.
type Box = { v: number | null };
const b: Box = { v: 1 };
const p: Box = b;
b.v = 5;
class A {
  static x = (p.v = null);
}
const r: number = (b.v ?? 9) + 0;
function main(): string {
  return String(r) + String(A.x);
}
