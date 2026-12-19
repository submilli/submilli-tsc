// result: 0
// A member a value reads through its index signature beside a string's
// own (its type the index signature's), a call of a `Record`'s member as
// the field's function, a tuple-bound type parameter's `length`, and a
// write by a literal key an index signature reads (INT-030, review
// round 9).
function len(x: Record<string, number> | string): number { return x.length; }
function lenKey(x: Record<string, number> | string): number { return x["length"]; }
function up(): string { return "U"; }
function upper(x: Record<string, () => string> | string): string { return x.toUpperCase(); }
function one(): number { return 1; }
function call(r: Record<string, () => number>): number { return r.k(); }
interface I { [k: string]: () => number }
function callI(r: I): number { return r.k(); }
function arity<T extends [number, number]>(x: T): number { return x.length; }
function arityOr<T extends [number, number]>(x: T | string): number { return x.length; }
type S = { [k: string]: number };
// (PRF-021, D-935) union-member-write: the write is made at the one object
// type both members are.
function write(x: Record<string, number> | S): number { const r: S = x; r["v"] = 1; return x["v"]; }
function main(): number {
  if (len("abc") !== 3 || len({ length: 7 }) !== 7) return 1;
  if (lenKey("ab") !== 2 || lenKey({ length: 4 }) !== 4) return 2;
  if (upper("ab") !== "AB" || upper({ toUpperCase: up }) !== "U") return 3;
  if (call({ k: one }) !== 1 || callI({ k: one }) !== 1) return 4;
  if (arity([1, 2]) !== 2 || arityOr([1, 2]) !== 2 || arityOr("abc") !== 3) return 5;
  if (write({}) !== 1) return 6;
  return 0;
}
