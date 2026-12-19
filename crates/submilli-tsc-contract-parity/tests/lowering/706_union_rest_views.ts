// result: 0
// Arguments of a rest parameter's union but of no one member (INT-081,
// I-250, D-479): a discriminated union's, their own tuple viewed as the
// union, which the callee narrows and reads; written, spread, at a
// declared function, a class's method (and one a union of classes
// dispatches), a constructor, a closure and an optional call.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function f(...xs: ["a", number] | ["b", number]): string { return xs[0] + String(xs[1]); }
function g(...xs: ["a", number] | ["b", number, string?]): string { if (xs[0] === "b") { return "B" + String(xs.length) + String(xs[2]); } return "A" + String(xs[1]); }
function h(...xs: [true] | [false]): number { return xs[0] ? 1 : 2; }
// (PRF-021, D-935) union-member-write: the element is written on each
// member, narrowed by the tag.
function q(...xs: [1, string] | [2, string]): number { if (xs[0] === 1) xs[1] = "w"; else xs[1] = "w"; return xs[0] + xs[1].length; }
function o(...xs: ["a", { v: number }] | ["b", { v: number }]): number { return xs[1].v; }
class A { t = "A"; m(...xs: ["a", number] | ["b", number]): string { return this.t + xs[0] + String(xs[1]); } }
class B { t = "B"; m(...xs: ["a", number] | ["b", number]): string { return this.t + xs[0] + String(xs[1] * 2); } }
class C { s: string; constructor(...xs: ["a", number] | ["b", number]) { this.s = xs[0] + String(xs[1]); } }
function main(): number {
  const k: "a" | "b" = Math.random() > 2 ? "a" : "b";
  const j: "a" | "b" = Math.random() > 2 ? "b" : "a";
  if (f(k, 1) !== "b1") return 1;
  if (g(k, 1) !== "B2undefined") return 2;
  if (g(j, 4) !== "A4") return 3;
  const b: boolean = Math.random() > 2;
  if (h(b) !== 2) return 4;
  const n: 1 | 2 = Math.random() > 2 ? 1 : 2;
  if (q(n, "zz") !== 3) return 5;
  const pair: ["a" | "b", number] = [k, 7];
  if (f(...pair) !== "b7") return 6;
  if (o(k, { v: 4 }) !== 4) return 7;
  const r: A | B = Math.random() > 2 ? new A() : new B();
  if (r.m(k, 3) !== "Bb6") return 8;
  if (new A().m(j, 1) !== "Aa1") return 9;
  if (new C(k, 5).s !== "b5") return 10;
  const c = (...xs: ["a", number] | ["b", number]): string => xs[0];
  if (c(k, 1) !== "b") return 11;
  const opt: { c?: (...xs: ["a", number] | ["b", number]) => string } = { c };
  if (opt.c?.(k, 2) !== "b") return 12;
  if (f(L("k", k), L("n", 3)) !== "b3") return 13;
  if (logged() !== "kn") return 14;
  return 0;
}
