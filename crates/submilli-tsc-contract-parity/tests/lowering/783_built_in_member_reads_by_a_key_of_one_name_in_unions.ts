// result: 9
// A built-in's member by a key of a type parameter of one name, through
// `?.`, whose value a union TypeScript types with the indexed access holds
// (INT-089, I-442): the map's `size`, or `undefined` (the read of the
// member at its own type, not the chain's, D-534).
function m<K extends "size">(t: Map<string, number> | undefined, k: K): number {
  const v = t?.[k];
  return v === undefined ? -1 : v;
}
function main(): number {
  const t = new Map<string, number>();
  t.set("a", 1);
  return m(t, "size") * 10 + m(undefined, "size");
}
