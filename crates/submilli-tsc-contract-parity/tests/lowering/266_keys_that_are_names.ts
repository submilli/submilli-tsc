// result: 0
// A key that is a name, initialized, reads and writes the element of an
// object type or the script's interface by its name, as JavaScript does
// (INT-030, fix check of round 13).
interface I { a: number; b: number }
const K = "a";
enum E { B = "b" }
function g(o: { a: number; b: number }, i: I): number {
  o[K] = 5;
  i[E.B] = 7;
  return o[K] + o[E.B] + i[K] + i[E.B];
}
function main(): number {
  if (g({ a: 1, b: 2 }, { a: 3, b: 4 }) !== 5 + 2 + 3 + 7) return 2;
  return 0;
}
