// result: 0
// A member named by a key of one literal type that is no literal (INT-080,
// I-270): a namespace's function, an intrinsic, a static method and a
// value's method, read and called as their property access is, the key
// evaluated after the receiver (after the operands around a name, under
// `!`, of a script's interface and an object type, of a union's values
// decided by the value, of an interface a string is held at); a method
// through a cast (I-395).
let log = "";
function logged(): string { return log; }
function g1(): number { log += "g"; return 1; }
interface H { m(): number }
class D implements H { v = 3; m(): number { return this.v; } }
const km = "m";
// (PRF-020, D-933: `length` is readonly, O-22 rejects a string's `slice`
// result at a writable `length`.)
interface S { slice(a: number): { readonly length: number } }
const ks = "slice";
class A { v = 1; m(): number { return this.v; } }
class B { w = 2; m(): number { return this.w * 10; } }
function onUnion(c: A | B): number { return c[km](); }
function onMixed(s: string | number[]): number { return s[ks](1).length; }
function key<T extends string>(k: T): T { log += k; return k; }
function main(): number {
  const k = "abs";
  if (Math[k](-2) !== 2) return 1;
  const n = "isInteger";
  if (!Number[n](2)) return 2;
  const f = Number[n];
  if (!f(3)) return 3;
  const j = "stringify";
  if (JSON[j](1) !== "1") return 4;
  const xs = [1];
  const p: "push" = "push";
  if (xs[p](4) !== 2 || xs.length !== 2) return 5;
  const s = "ab";
  const u = "toUpperCase";
  if (s[u]() !== "AB") return 6;
  if (Math[key("max")](1, 5) !== 5) return 7;
  if (typeof console[key("log")] !== "function") return 8;
  if (logged() !== "maxlog") return 9;
  const m = new Map<string, number>();
  const g: "get" = "get";
  m.set("a", 1);
  if (m[g]("a") !== 1) return 10;
  if (typeof s[u] !== "function") return 11;
  if ((xs[p] as (x: number) => unknown)(7) !== 3 || xs[2] !== 7) return 12;
  if ((g1(), Math)[k](-3) !== 3 || logged() !== "maxlogg") return 13;
  if (xs[p]!(8) !== 4) return 14;
  const h: H = new D();
  if (h[km]() !== 3) return 15;
  const o: { m(): number } = { m() { return 4; } };
  if (o[km]() !== 4) return 16;
  const held: S = "abc";
  if (held[ks](1).length !== 2) return 17;
  if (onUnion(new A()) + onUnion(new B()) !== 21) return 18;
  if (onMixed("abc") !== 2 || onMixed([1, 2, 3]) !== 2) return 19;
  return 0;
}
