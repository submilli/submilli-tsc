// result: 0
// Members of an element by a key of a type parameter (INT-080, I-370):
// TypeScript reads them through the element's base constraint: a class's
// fields, methods and accessors, a string's and a number's methods, an
// optional chain's, and a copy of an element whose bound is an object type
// read so (`{ ...p[k] }`).
class Q { x = 1; m(): number { return this.x + 1; } get g(): number { return 7; } }
class R { x = 2; m(): number { return 20; } get g(): number { return 8; } }
class P { a = new Q(); b = new Q(); r = new R(); s = "str"; n = 4; }
interface J { a: { x: number }; b: { x: number } }
function t<K extends "a" | "b">(p: P, k: K): number { return p[k].x + p[k].m() + p[k].g; }
function w<K extends "a" | "r">(p: P, k: K): number { const q = p[k]; return q.x + q.m(); }
function len<K extends "s">(p: P, k: K): number { return p[k].length + p[k].charCodeAt(0); }
function fix<K extends "n">(p: P, k: K): string { return p[k].toFixed(1); }
function mixed<K extends "s" | "n">(p: P, k: K): string { return p[k].toString(); }
function opt<K extends "a">(p: P | undefined, k: K): number | undefined { return p?.[k].x; }
function gen<T extends { v: number[] }, K extends "v">(t: T, k: K): number { return t[k].length + t[k][0]; }
function copy<K extends "a" | "b">(p: J, k: K): number { const o = { ...p[k], z: 2 }; return o.x + o.z; }
function alone<K extends "a" | "b">(p: J, k: K): number { const o = { ...p[k] }; return o.x; }
function main(): number {
  const p = new P();
  if (t(p, "a") !== 10) return 1;
  if (w(p, "r") !== 22 || w(p, "a") !== 3) return 2;
  if (len(p, "s") !== 118) return 3;
  if (fix(p, "n") !== "4.0") return 4;
  if (mixed(p, "s") !== "str" || mixed(p, "n") !== "4") return 5;
  if (opt(p, "a") !== 1 || opt(undefined, "a") !== undefined) return 6;
  if (gen({ v: [3, 4] }, "v") !== 5) return 7;
  if (copy({ a: { x: 2 }, b: { x: 3 } }, "b") !== 5) return 8;
  if (alone({ a: { x: 2 }, b: { x: 3 } }, "a") !== 2) return 9;
  return 0;
}
