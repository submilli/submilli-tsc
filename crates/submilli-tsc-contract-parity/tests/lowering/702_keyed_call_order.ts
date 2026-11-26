// result: 0
// A call by a key of one literal type that runs an effect (INT-080, I-270,
// review round 2): JavaScript evaluates the receiver, the key, then the
// arguments, each once, whatever the receiver: an object type, a type
// parameter bounded by one, a union of them, a cast, an interface, a union
// of classes, a union with a primitive and a method beside a field; and a
// class's optional method by a key of a type parameter under `!`.
let log = "";
function logged(): string { return log; }
function R<T>(v: T): T { log += "r"; return v; }
function K<T extends string>(k: T): T { log += "k"; return k; }
function A(n: number): number { log += "a"; return n; }
interface I { v: number; m(x: number): number }
class C implements I { v = 3; m(x: number): number { return x + this.v; } }
class D { w = 1; m(x: number): number { return x * 10; } }
function obj(o: { v: number; m(x: number): number }): number { return R(o)[K("m")](A(1)); }
function gen<T extends { m(x: number): number }>(t: T): number { return R(t)[K("m")](A(1)); }
function uni(u: { m(x: number): number } | { m(x: number): number; z: 1 }): number { return R(u)[K("m")](A(1)); }
function cast(o: { m(x: number): number }): unknown { return (R(o)[K("m")] as (x: number) => unknown)(A(1)); }
function itf(i: I): number { return R(i)[K("m")](A(1)); }
function cls(c: C | D): number { return R(c)[K("m")](A(1)); }
function str(s: string | number[]): number { return R(s)[K("slice")](A(1)).length; }
function fld(x: number | { toFixed?: (d: number) => string }): string { return R(x)[K("toFixed")]!(A(1)); }
function check(n: number, f: () => unknown, want: unknown): number { log = ""; const got = f(); return got === want && logged() === "rka" ? 0 : n; }
class P { v = 5; m?(): number; n(): number { return this.v; } }
class Q extends P { m(): number { return this.v * 2; } }
function asserted<K extends "m">(p: P, k: K): number { return p[k]!(); }
function main(): number {
  if (asserted(new Q(), "m") !== 10) return 20;
  const o = { v: 3, m(x: number): number { return x + 3; } };
  return check(1, () => obj(o), 4) || check(2, () => gen(o), 4) || check(3, () => uni(o), 4)
    || check(4, () => cast(o), 4) || check(5, () => itf(new C()), 4) || check(6, () => cls(new D()), 10)
    || check(7, () => str("abc"), 2) || check(8, () => fld(2), "2.0") || check(9, () => fld({ toFixed: (d: number) => "t" + d }), "t1");
}
