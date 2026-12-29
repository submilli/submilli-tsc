// result: 0
// A member every value has (`toString`) written by name on a union that
// holds a primitive, as on a value of `{}` (INT-030, review round 11).
function custom(): string { return "custom"; }
// (PRF-021, D-935) union-member-write: the writes are made on each member,
// narrowed by `typeof`. (PRF-024, D-949) method-slot-write: an assignment
// of the method is rejected since; `Object.assign` writes the object's own
// property alike, and the string's arm, which no run reaches, has no
// accepted form.
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method.
function w(x: string | { a: number }): number { if (typeof x !== "string") Object.assign(x, { toString: custom } as object); return 0; }
function k(x: string | { a: number }): number { if (typeof x !== "string") Object.assign(x, { ["toString"]: custom } as object); return 0; }
function main(): number {
  const o = { a: 1 };
  if (w(o) !== 0 || k({ a: 2 }) !== 0) return 1;
  if (String(o) !== "custom") return 2;
  return 0;
}
