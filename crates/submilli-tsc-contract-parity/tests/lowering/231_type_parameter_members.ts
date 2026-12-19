// result: 0
// A member of a type parameter's value whose bound a primitive satisfies
// (D-234): the value is held as it is and read by its own run-time tag,
// its objects through the bound (INT-030).
function shout(): string {
  return "OBJ";
}
function up<T extends Pick<String, "toUpperCase">>(x: T): string {
  return x.toUpperCase();
}
// (PRF-020, D-933: the bound's `length` is readonly, O-22 rejects a string
// at a writable `length`.)
function size<T extends { readonly length: number }>(x: T): number {
  return x.length;
}
function main(): number {
  if (up("ab") !== "AB") return 1;
  if (up({ toUpperCase: shout }) !== "OBJ") return 2;
  if (size("abc") !== 3) return 3;
  if (size({ length: 4 }) !== 4) return 4;
  return 0;
}
