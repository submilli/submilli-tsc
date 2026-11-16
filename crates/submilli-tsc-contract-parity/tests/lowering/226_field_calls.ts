// result: 0
// A call of a property that holds a function, also where the value
// decides (INT-030): `CallClosure` of the field's read.
function seven(): number {
  return 7;
}
function twice(n: number): number {
  return n * 2;
}
function shout(): string {
  return "OBJ";
}
interface Holder {
  f: (n: number) => number;
}
function upper(x: string | { toUpperCase: () => string }): string {
  return x.toUpperCase();
}
function main(): number {
  const o: { f: () => number } = { f: seven };
  if (o.f() !== 7) return 1;
  const h: Holder = { f: twice };
  if (h.f(3) !== 6) return 2;
  if (upper("ab") !== "AB") return 3;
  if (upper({ toUpperCase: shout }) !== "OBJ") return 4;
  return 0;
}
