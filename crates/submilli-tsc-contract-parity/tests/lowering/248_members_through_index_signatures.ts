// result: 0
// A member no property declares, read as the checker reads it, through
// the value's applicable index signature (INT-030, review round 8): a
// `Record`'s or an index signature's by name on a union, a string's
// element at an array index, and `undefined` for a primitive with
// neither.
function rr(x: Record<string, number> | Record<string, string>): number | string { return x.v; }
type S = { [k: string]: number };
function ss(x: S | { [k: string]: string }): number | string { return x["v"]; }
interface I { [k: string]: number }
function ii(x: I | { v: number }): number { return x.v; }
function rv(x: Record<string, number> | { v: number }): number { return x["v"] + x.v; }
function el(x: string | { 0?: string; length: number }): string | undefined { return x[0]; }
type W = { Infinity?: number; length: number };
function inf(w: W): number { return w.Infinity ?? w.length; }
function one(): number { return 1; }
function two(): number { return 2; }
function call(x: Record<string, () => number> | { g: () => number; w: string }): number { return x.g(); }
function main(): number {
  if (rr({ v: 2 }) !== 2 || rr({ v: "a" }) !== "a") return 1;
  if (ss({ v: 3 }) !== 3) return 2;
  if (ii({ v: 4 }) !== 4) return 3;
  if (rv({ v: 5 }) !== 10) return 4;
  if (el({ 0: "z", length: 1 }) !== "z" || el({ length: 0 }) !== undefined) return 5;
  if (el("abc") !== "a") return 7;
  if (inf({ length: 6 }) !== 6 || inf({ Infinity: 7, length: 0 }) !== 7) return 6;
  if (call({ g: one }) + call({ g: two, w: "" }) !== 3) return 8;
  return 0;
}
