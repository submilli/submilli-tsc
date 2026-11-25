// result: 6o
// A built-in method an array holds at an object type, called as the
// field's function (I-271's program (a)): JavaScript runs `Array#at` on
// the array, `6`, and the object's own function, `o`. (It threw at
// `15a099b1`; it runs since the re-pin to `d9907470`, INT-054.)
type At = { at: (i: number) => unknown };
function t(x: At): string {
  return String(x.at(1));
}
function main(): string {
  const arr: At = [5, 6];
  return t(arr) + t({ at: (i: number) => "o" });
}
