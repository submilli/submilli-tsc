// result: 0
// A primitive held at the script's interface (D-234): its property read
// and its method called through the primitive's own interface, an object's
// through the interface's vtable (INT-030).
// (PRF-020, D-933: `length` is readonly, O-22 rejects a string at a
// writable `length`.)
interface HasLength {
  readonly length: number;
}
interface HasUpper {
  toUpperCase(): string;
}
function shout(): string {
  return "OBJ";
}
function b(o: HasLength): number {
  return o.length;
}
function up(o: HasUpper): string {
  return o.toUpperCase();
}
function main(): number {
  if (b("ab") !== 2) return 1;
  if (b({ length: 4 }) !== 4) return 2;
  if (up("ab") !== "AB") return 3;
  if (up({ toUpperCase: shout }) !== "OBJ") return 4;
  return 0;
}
