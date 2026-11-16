// result: 0
// The spread of a value of an object type into an object literal (INT-019):
// its fields are copied when the spread runs, a later member overwrites
// them, and an optional field the source lacks leaves an earlier value in
// place, as JavaScript's `{ a: 1, ...{} }` keeps `a: 1`.
type Base = { a: number; b: string };
type Maybe = { a?: number };
function main(): number {
  const base: Base = { a: 1, b: "x" };
  const copy = { ...base };
  if (copy.a !== 1 || copy.b !== "x") return 1;
  const over = { ...base, a: 2 };
  if (over.a !== 2 || over.b !== "x") return 2;
  const wider: Maybe = { a: 3 };
  const under = { ...wider, ...base };
  if (under.a !== 1) return 3;
  const none: Maybe = {};
  const kept = { a: 7, ...none };
  if (kept.a !== 7) return 4;
  const some: Maybe = { a: 8 };
  const replaced = { a: 7, ...some };
  if (replaced.a !== 8) return 5;
  const later = { ...base, c: true };
  later.a = 9;
  if (base.a !== 1) return 6;
  if (!later.c) return 7;
  return 0;
}
