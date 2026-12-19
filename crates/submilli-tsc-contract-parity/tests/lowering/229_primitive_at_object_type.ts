// result: 0
// A primitive held at an object type its apparent type satisfies
// (D-234): a member of such a type is read by the value (INT-030).
// Until `00c48549` (SUB-2263, INT-041's re-pin) the back end trapped
// where the value entered the place, row `built-in-object-slot`.
// (PRF-020, D-933: `length` is readonly, O-22 rejects a string at a
// writable `length`.)
interface HasLength {
  readonly length: number;
}
function a(o: { readonly length: number }): number {
  return o.length;
}
function b(o: HasLength): number {
  return o["length"];
}
function main(): number {
  if (a("abc") !== 3) return 1;
  if (a({ length: 7 }) !== 7) return 2;
  if (b("ab") !== 2) return 3;
  if (b({ length: 4 }) !== 4) return 4;
  return 0;
}
