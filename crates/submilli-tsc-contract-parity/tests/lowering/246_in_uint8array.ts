// result: 0
// `in` on a `Uint8Array`, by an index and by a property name, as
// JavaScript answers it (INT-030), and the back end since the engine 0.6.7
// (SUB-1834, row `in-typed-array`).
function has(o: object, k: string): boolean {
  return k in o;
}
function main(): number {
  const u = new Uint8Array(2);
  if (!(1 in u)) return 1;
  if (5 in u) return 2;
  if (!("length" in u)) return 3;
  if (!has(u, "0")) return 4;
  return 0;
}
