// result: 0
// A call of an element by a key of a type parameter whose bound names one
// method (INT-080, I-363): TypeScript calls `c[k]` through its base
// constraint, and JavaScript calls the member on its receiver (`this` is
// `c`): of an interface's value, a class's instance, with arguments, under
// `!` and in parentheses, and a field read so.
interface I { x: number; m(): number; f(a: number, b?: string): string }
class C { y = 4; m(): number { return this.y; } }
class D implements I {
  x = 2;
  m(): number { return this.x + 9; }
  f(a: number, b?: string): string { return String(a) + (b ?? "-"); }
}
function call<K extends "m">(c: I, k: K): number { return c[k](); }
function callf<K extends "f">(c: I, k: K): string { return c[k](1) + c[k](2, "z"); }
function callc<K extends "m">(c: C, k: K): number { return c[k](); }
function asserted<K extends "m">(c: I, k: K): number { return c[k]!(); }
function paren<K extends "m">(c: I, k: K): number { return (c[k])(); }
function readx<K extends "x">(c: I, k: K): number { const v = c[k]; return v + 1; }
function main(): number {
  const d = new D();
  if (call(d, "m") !== 11) return 1;
  if (callf(d, "f") !== "1-2z") return 2;
  if (callc(new C(), "m") !== 4) return 3;
  if (asserted(d, "m") !== 11) return 4;
  if (paren(d, "m") !== 11) return 5;
  if (readx(d, "x") !== 3) return 6;
  return 0;
}
