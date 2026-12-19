// result: 0
// Narrowed reads by a key that is a number's name of a value read by name
// (`r["1"]`, `r["NaN"]`, an enum's or a constant's), a member of a union
// or an intersection by a literal key as its property access, and the
// narrowing of an element by a key of a union of literals (INT-030,
// review round 5).
function f(r: Record<string, number | undefined>): number {
  if (r["1"] !== undefined) { return r["1"] + 1; }
  if (r["NaN"] !== undefined) { return r["NaN"] + 2; }
  return 0;
}
interface R { [k: string]: number | undefined }
function h(r: R): number {
  if (r["2"] !== undefined) { return r["2"] + 1; }
  return 0;
}
enum E { A = "1" }
const K = "NaN";
function e(r: Record<string, number | undefined>): number {
  if (r[E.A] !== undefined) { return r[E.A] + 1; }
  if (r[K] !== undefined) { return r[K] + 3; }
  return 0;
}
function n(o: { NaN: number | null }): number {
  if (o["NaN"] !== null) { return o["NaN"] + 1; }
  return 0;
}
type X = { v: number; k: "a" } | { v: string; k: "b" };
function u(x: X): number { const v = x["v"]; return typeof v === "number" ? v : v.length; }
interface I { v: number; i: number }
interface J { v: number; j: string }
function ij(x: I | J): number { return x["v"] + x.v; }
// (PRF-021, D-935) union-member-write: the write by a literal key is made on
// each member, narrowed by `in`.
function w(x: { v: number } | { v: number; w: string }): number { if ("w" in x) x["v"] = 9; else x["v"] = 9; return x.v; }
type N = { v: number | null } | { v: string | null; w: number };
function nn(x: N): number {
  if (x["v"] !== null) { const v = x["v"]; return typeof v === "number" ? v : v.length; }
  return -1;
}
type O = { a: number | null; b: number | null };
function ok(o: O, k: "a" | "b"): number { if (o[k] !== null) return o[k] + 1; return 0; }
// (PRF-021, D-935) generic-limits: the tuples are held at an object type
// of their elements' keys, which the key of a union of literals reads.
function ti(t: [number | null, number | null], i: 0 | 1): number { const x: { 0: number | null; 1: number | null } = t; if (x[i] !== null) return x[i] + 1; return 0; }
enum F { A, B }
function te(t: [number | null, number | null], i: F): number { const x: { [F.A]: number | null; [F.B]: number | null } = t; if (x[i] !== null) return x[i] + 1; return 0; }
function main(): number {
  if (f({ "1": 4 }) !== 5 || f({ "NaN": 1 }) !== 3 || f({}) !== 0) return 1;
  if (h({ "2": 1 }) !== 2) return 2;
  if (e({ "1": 1 }) !== 2 || e({ "NaN": 1 }) !== 4) return 3;
  if (n({ NaN: 1 }) !== 2 || n({ NaN: null }) !== 0) return 4;
  if (u({ v: 4, k: "a" }) * 10 + u({ v: "abc", k: "b" }) !== 43) return 5;
  if (ij({ v: 4, i: 1 }) !== 8) return 6;
  if (w({ v: 1 }) !== 9) return 7;
  if (nn({ v: 2 }) !== 2 || nn({ v: "ab", w: 1 }) !== 2 || nn({ v: null }) !== -1) return 8;
  if (ok({ a: null, b: 4 }, "b") * 10 + ok({ a: null, b: 4 }, "a") !== 50) return 9;
  if (ti([null, 4], 1) * 10 + ti([null, 4], 0) !== 50) return 10;
  if (te([null, 4], F.B) * 10 + te([null, 4], F.A) !== 50) return 11;
  return 0;
}
