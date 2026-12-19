// result: 0
// A property a primitive the receiver may hold has no such property
// reads `undefined` for the primitive (D-234: a string is a value of
// `{ foo?: number; readonly length: number }`), the objects' field by name
// (INT-030, review round 7). Until `00c48549` (INT-041's re-pin) the
// back end trapped where the string entered the place (SUB-2263, row
// `built-in-object-slot`).
// (PRF-020, D-933: `length` is readonly where a string is held, O-22
// rejects a string at a writable `length`.)
type W = { foo?: number; readonly length: number };
function f(w: W): number { const v = w.foo; return v === undefined ? w.length : v; }
function g(w: W): number { const v = w["foo"]; return v === undefined ? w.length : v; }
type L = { label?: string; toUpperCase(): string };
function h(w: L): string { return w.label ?? w.toUpperCase(); }
interface I { foo?: number; readonly length: number }
function i(w: I): number { return w.foo ?? w.length; }
function x(w: { length: number } & { tag?: string }): string { return w.tag ?? "none"; }
type W2 = { readonly length?: number; extra?: string };
function e(o: W2): string | undefined { return o.extra; }
function n(w: W): number { if (w.foo !== undefined) { return w.foo; } return -1; }
function up(): string { return "U"; }
function main(): number {
  if (f({ length: 2 }) !== 2 || f({ foo: 9, length: 2 }) !== 9 || f("abc") !== 3) return 1;
  if (g("ab") !== 2) return 2;
  if (h("ab") !== "AB" || h({ label: "l", toUpperCase: up }) !== "l") return 3;
  if (i("abcd") !== 4 || i({ foo: 1, length: 0 }) !== 1) return 4;
  if (x({ length: 1, tag: "t" }) !== "t" || x({ length: 1 }) !== "none") return 5;
  if (e("abc") !== undefined || e({ extra: "x" }) !== "x") return 6;
  if (n("abc") !== -1 || n({ foo: 3, length: 0 }) !== 3) return 7;
  return 0;
}
