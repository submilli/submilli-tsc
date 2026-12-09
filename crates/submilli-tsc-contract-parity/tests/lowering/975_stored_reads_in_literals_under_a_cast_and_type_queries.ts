// result: 0
// Rows `missing-read-storage` and `missing-value` (INT-141, D-780): a
// literal under a written cast of its own type whose member or element
// takes a read that may find no value as `undefined` (a stored read or a
// plain one) is the literal in the cast's place; a type query of a place
// (`typeof G`) reads nothing at run time.
class C { v: number | undefined = 0; }
let G: number | undefined = 0;
function a(xs: number[]): number { G = xs[5]; const o = { v: G } as { v: number | undefined }; return o.v ?? 17; }
function b(xs: number[]): number { G = xs[5]; const ys = [G] as (number | undefined)[]; return ys[0] ?? 18; }
function c(xs: number[]): number { return (({ v: xs[5] } as { v: number | undefined }).v ?? 17) + (([xs[6]] as (number | undefined)[])[0] ?? 2); }
function d(xs: number[], p: number | undefined = 0): number {
  const k = new C();
  p = xs[5];
  k.v = xs[6];
  return (({ v: p } as { v: number | undefined }).v ?? 1) + (({ w: k.v } as { w: number | undefined }).w ?? 2) + (({ v: p, w: 3 } as { v: number | undefined; w?: number }).v ?? 4);
}
function e(xs: number[]): number { G = xs[5]; let t: typeof G = 1; type T = typeof G; const u: T = 2; return t + (u ?? 0); }
function main(): number {
  let failures = 0;
  if (a([1]) !== 17) failures++;
  if (b([1]) !== 18) failures++;
  if (c([1]) !== 19) failures++;
  if (d([1]) !== 7) failures++;
  if (e([1]) !== 3) failures++;
  return failures;
}
