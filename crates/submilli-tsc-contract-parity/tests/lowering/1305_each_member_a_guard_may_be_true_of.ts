// result: 0
// Where a guard is `true`, each member of the union that may be of its type
// stays (row `guard-drops-member`, O-437), and a type variable is
// TypeScript's.
type B = { k: "b"; y: number | null };
type C = { k: "c"; y: number | null };
function hasY(v: { y: number | null }): v is { y: number } {
  return v.y !== null;
}
function read(v: B | C): string {
  if (v.k === "b" && !hasY(v)) return "none";
  if (hasY(v)) {
    const y: number = v.y;
    return v.k + (y + 1);
  }
  return "null " + v.k;
}
type P = { readonly a: number | null; k: 1 };
type Q = { readonly a: number; k: 2 };
function isSet(v: { readonly a: number | null }): v is { readonly a: number } {
  return v.a !== null;
}
function sum(v: P | Q): number {
  if (isSet(v)) return v.k + v.a;
  const only: 1 = v.k;
  return -only;
}
function toArray<T>(x: T | T[]): T[] {
  return Array.isArray(x) ? x : [x];
}
function main(): number {
  if (read({ k: "c", y: 1 }) !== "c2" || read({ k: "b", y: 1 }) !== "b2") return 1;
  if (read({ k: "c", y: null }) !== "null c" || read({ k: "b", y: null }) !== "none") return 2;
  if (sum({ a: 1, k: 1 }) !== 2 || sum({ a: 1, k: 2 }) !== 3 || sum({ a: null, k: 1 }) !== -1) return 3;
  return toArray(3).length + toArray(["a", "b"]).length === 3 ? 0 : 4;
}
