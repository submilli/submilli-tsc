// result: 0
// An instantiation expression as a call's callee, of a value and of a value
// that may be `undefined` (`(o.f<number>)?.(4)`), read as a value of one
// that may be `undefined` (`undefined`, or its instance), and a value of a type
// parameter bounded by an intersection of function types (INT-082, I-395,
// D-483): the value called at the instantiation's type arguments, its
// receiver passed; the overload the call resolved to.
let log = "";
function id<T>(x: T): T { log += "i"; return x; }
function O(o: { f?: typeof id; h?: typeof id }): { f?: typeof id; h?: typeof id } { log += "o"; return o; }
function A(x: number): number { log += "a"; return x; }
class K { k = 5; g<T>(x: T): number { return this.k; } }
function p(o: { f: typeof id }): number { return (o.f<number>)(4); }
function q(g: typeof id): number { return (g<number>)(4); }
// (PRF-020, D-933) `r`'s and `v`'s parameters declare both of `O`'s optional
// members, so that they are passed on to `O` (`optional-member-width`).
function r(o: { f?: typeof id; h?: typeof id }): number { return (O(o).f<number>)?.(A(4)) ?? 0; }
function s(o: K | undefined): number { return (o?.g<string>)?.("s") ?? 0; }
function v(o: { f?: typeof id; h?: typeof id }): number { const g = O(o).h<number>; return g === undefined ? -1 : g(4); }
function w(h?: typeof id): string { const g = h<string>; return g ? g("s") : "none"; }
type Both = ((x: number) => number) & ((x: string) => number);
function call<F extends Both>(f: F): number { return f(1) + f("ab"); }
function opt<F extends Both>(f: F | undefined): number { return (f?.(1) ?? 100) + (f?.("ab") ?? 100); }
function prop<F extends Both>(o: { f: F }): number { return o.f(1) + o.f("ab"); }
function main(): number {
  if (p({ f: id }) !== 4 || q(id) !== 4) return 1;
  log = "";
  if (r({ f: id }) + r({}) !== 4 || log !== "oaio") return 2;
  if (s(new K()) !== 5 || s(undefined) !== 0) return 3;
  log = "";
  if (v({ h: id }) !== 4 || v({}) !== -1 || log !== "oio") return 5;
  if (w(id) !== "s" || w() !== "none") return 6;
  const g = ((x: number | string) => typeof x === "number" ? x : x.length) as Both;
  if (call(g) !== 3 || opt(g) !== 3 || opt(undefined) !== 200 || prop({ f: g }) !== 3) return 4;
  return 0;
}
