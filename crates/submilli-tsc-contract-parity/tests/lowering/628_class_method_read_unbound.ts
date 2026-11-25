// result: -1-1
// A class's method read off its instance as a field's value is
// JavaScript's unbound method: a call with no receiver (through a comma,
// or of a variable that holds it) runs it with `this` `undefined`.
// Upstream's back end at `d9907470` binds the read to the instance, `11`
// (SUB-2495; found by INT-054's review, round 2).
class C {
  v = 3;
  m(): number {
    return this === undefined ? -1 : 1;
  }
}
type O = { v: number; m: () => number };
function main(): string {
  const o: O = new C();
  const g = o.m;
  return String((0, o.m)()) + String(g());
}
