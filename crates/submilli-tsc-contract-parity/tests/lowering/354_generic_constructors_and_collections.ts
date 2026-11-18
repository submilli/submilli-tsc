// result: 0
// A `new` through a generic construct signature of the global scope,
// with its type arguments written or inferred, and the generic methods
// of the collections (INT-036).
function main(): number {
  const m = new Map<string, number>();
  m.set("a", 1);
  if (m.get("a") !== 1 || m.size !== 1) { return 1; }
  const filled = new Map([["x", 1], ["y", 2]]);
  if (filled.size !== 2 || filled.get("y") !== 2) { return 2; }
  const s = new Set<number>();
  s.add(1);
  s.add(1);
  s.add(2);
  if (s.size !== 2) { return 3; }
  const t = new Set(["a", "b"]);
  if (!t.has("b")) { return 4; }
  const u = s.union(new Set([9]));
  if (u.size !== 3) { return 5; }
  const i = s.intersection(new Set([2, 3]));
  if (i.size !== 1 || !i.has(2)) { return 6; }
  if (!s.isSubsetOf(new Set([1, 2, 3]))) { return 7; }
  const d = s.difference(new Set([1]));
  if (d.size !== 1) { return 8; }
  const e = Object.fromEntries([["k", 1], ["l", 2]]);
  if (e.k !== 1 || e.l !== 2) { return 9; }
  const g = Object.groupBy([1, 2, 3], (x) => (x % 2 === 0 ? "even" : "odd"));
  if ((g.odd ?? []).length !== 2) { return 10; }
  const mg = Map.groupBy([1, 2, 3], (x) => x % 2);
  if ((mg.get(1) ?? []).length !== 2) { return 11; }
  const a = Object.assign({ a: 1, b: 0 }, { b: 2 });
  if (a.a !== 1 || a.b !== 2) { return 12; }
  return 0;
}
