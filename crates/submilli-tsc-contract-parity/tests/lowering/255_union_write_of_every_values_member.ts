// result: 0
// A member every value has (`toString`) written by name on a union that
// holds a primitive, as on a value of `{}` (INT-030, review round 11).
function custom(): string { return "custom"; }
// (PRF-021, D-935) union-member-write: the writes are made on each member,
// narrowed by `typeof`.
function w(x: string | { a: number }): number { if (typeof x === "string") x.toString = custom; else x.toString = custom; return 0; }
function k(x: string | { a: number }): number { if (typeof x === "string") x["toString"] = custom; else x["toString"] = custom; return 0; }
function main(): number {
  const o = { a: 1 };
  if (w(o) !== 0 || k({ a: 2 }) !== 0) return 1;
  if (String(o) !== "custom") return 2;
  return 0;
}
