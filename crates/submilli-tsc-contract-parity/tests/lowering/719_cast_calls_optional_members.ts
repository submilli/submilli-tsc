// result: 0
// An optional member under `!` through a cast, and a `?.` call through a
// cast to `F | undefined` of a class's method or of a member a primitive
// has as a method (INT-082, I-395, D-483): JavaScript erases the casts and
// calls the member on its receiver.
class C { k = 3; m(x: 1): number { return this.k + x; } }
function a(o: { k: number; m?(x: number): number }): unknown { return (o.m! as (x: number) => unknown)(1); }
function b(c: C | undefined): number { return ((c?.m as ((x: 1) => number) | undefined)?.(1)) ?? 0; }
function d(c: C): number { return ((c.m as ((x: 1) => number) | undefined)?.(1)) ?? 0; }
function e(h: string | { at?: (i: number) => string }): unknown { return (h.at as ((i: number) => unknown) | undefined)?.(1) ?? "none"; }
function g(h: string): unknown { return (h.at as ((i: number) => string | undefined) | undefined)?.(1) ?? "none"; }
function i(h: string | { at?(i: number): string }): unknown { return (h.at! as (i: number) => unknown)(0); }
function j(o: { f?: (x: number) => number }): unknown { return (o.f as ((x: number) => unknown) | undefined)?.(1) ?? "none"; }
function main(): number {
  if (a({ k: 3, m: (x: number) => 3 + x }) !== 4) return 1;
  if (b(new C()) !== 4 || b(undefined) !== 0) return 2;
  if (d(new C()) !== 4) return 3;
  if (e("xy") !== "y" || e({}) !== "none" || e({ at: (n: number) => "o" + n }) !== "o1") return 4;
  if (g("xy") !== "y") return 5;
  if (i("xy") !== "x" || i({ at: (n: number) => "p" + n }) !== "p0") return 6;
  if (j({ f: (x: number) => x + 1 }) !== 2 || j({}) !== "none") return 7;
  return 0;
}
