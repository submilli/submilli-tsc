// result: 0
// What another name, a container, a call and a cast give of an empty array (PRF-455, D-2102 to
// D-2108): each program is one that tests/empty_containers.rs of the product accepts, with Node's
// result. (But those of `c.x[0] ?? "q"`, whose lowering is INT-546's.)
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
type SN = string | number;
function upper(xs: readonly string[]): string {
  return xs.map((x) => x.toUpperCase()).join();
}
function wrap<X>(x: X): { v: X } {
  return { v: x };
}
class A32 { xs = []; }
class A38 { xs; constructor(k: boolean) { let b: string[] = []; let o: SN[] = []; if (k) { this.xs = (b = []); b.push("q"); const t: string = this.xs[0]!; t.length; } else this.xs = (b = []); } }
function case1(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; const d = { ...c }; d.x = (o = []); o.push(1); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case2(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; const d = c; d.x = (o = []); d.x = (b = []); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case3(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; const d = c; d.x = (o = []); c.x = (b = []); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case4(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const d = { x: (b = []) }; d.x = (o = []); d.x = (b = []); const c = d; b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case5(): string {
  let b: string[] = [];
  const c = { x: (b = []) }; const f = (e: typeof c): void => { e.x = (b = []); }; f(c); b.push("x"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case6(): string {
  let b: string[] = [];
  const c = { x: (b = []), y: 1 }; const d = c; d.y = 2; d.x = (b = []); b.push("z"); const t: string = c.x[0]!; return t.toUpperCase() + String(c.y);
}
function case7(): string {
  const c = [[1], [2]]; const d = c; d.push([3]); d[0] = [4]; return String(c[0]![0]! + 1);
}
function case8(): string {
  let o: SN[] = [];
  let b: string[] = [];
  function f() { const c = { x: (b = []) }; c.x = (o = []); c.x = (b = []); b.push("s"); return c; } const t: string = f().x[0]!; return t.toUpperCase();
}
function case9(): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const u: typeof c = c; return String(u.length);
}
function case10(): string {
  let b: string[] = [];
  const c = (b = []); const u: never[] = []; return String(u.length + c.length);
}
function case11(): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const u: { v: never } = { v: c[0]! as never }; return String(u.v);
}
function case12(w: boolean): string {
  type V = { v: string }; const m = { x: [] }; (m.x as V[]).push({ v: "1" }); const h = w ? m.x[0]! : { v: "a" }; const t: string = h.v; return t.toUpperCase();
}
function case13(w: boolean): string {
  type F = () => string; const m = { x: [] }; (m.x as F[]).push(() => "1"); const h = w ? m.x[0]! : () => "a"; const t: string = h(); return t.toUpperCase();
}
function case14(w: boolean): string {
  type V = { v: string | number }; const m = { x: [] }; (m.x as V[]).push({ v: 1 }); const h = w ? m.x[0]! : { v: "a" }; if (typeof h.v === "string") { const t: string = h.v; return t.toUpperCase(); } return "";
}
function case15(w: boolean): string {
  const m = { x: [] }; (m.x as string[][]).push(["1"]); const h = w ? m.x[0]! : ["a"]; let r = ""; for (const x of h) { const t: string = x; r += t.toUpperCase(); } return r + h.length.toFixed() + h[0]!.length;
}
function case16(w: boolean): string {
  type V = { v: string | number }; const m = { x: [] }; (m.x as V[]).push({ v: 1 }); const h = w ? m.x[0]! : { v: 2 }; return String(h.v * 2);
}
function case17(w: boolean): string {
  let b: string[] = [];
  type V = { v: string }; const m = { x: [] }; (m.x as V[]).push({ v: "b" }); const h = w ? m.x[0]! : { v: "a" }; const n: number = h.v.length; return h.v.trim() + n + (h.v + 1).toUpperCase();
}
function case18(): string {
  let b: string[] = [];
  const c = new Map([["a", (b = [])]]); c.set("b", (b = [])); b.push("s"); const t: string = c.get("b")![0]!; return t.toUpperCase();
}
function case19(): string {
  const m = new Map([["k", []]]); (m.get("k")! as string[]).push("x"); const t: string = m.get("k")![0]!; return t.toUpperCase();
}
function case20(): string {
  let b: string[] = [];
  const e = (b = []); b.push("x"); const g = { b: "q" }; Object.assign(g, { b: e[0]! }); return g.b.toUpperCase();
}
function case21(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const e = (o = []); o.push(1); const g = { b: "q" }; Object.assign(g, { c: e[0]! }); return g.b.toUpperCase();
}
function case22(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; Object.assign(c, { x: (o = []) }); c.x = (b = []); b.push("x"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case23(): string {
  let b: string[] = [];
  const xs = []; xs.push((b = [])); b.push("1"); const t: string = xs[0]![0]!; return t.toUpperCase();
}
function case24(): string {
  const q = new Map([["a", 1]]); const m = new Map([["k", []]]); (m.get("k")! as SN[]).push("x"); const t: SN = m.get("k")![0]!; return String(t) + String(q.get("a"));
}
function case25(): string {
  let b: string[] = [];
  const c = new Map([["a", (b = [])]]).set("b", (b = [])); b.push("1"); const t: string = c.get("b")![0]!; return t.toUpperCase();
}
function case26(): string {
  let b: string[] = [];
  const c = new Map([["a", []]]); c.set("b", (b = [])); let r = ""; c.forEach((z) => { r += upper(z); }); return r;
}
function case27(): string {
  let b: string[] = [];
  const c = new Map([["a", []]]); c.set("b", (b = [])); return upper(c.get("a")!);
}
function case28(): string {
  let b: string[] = [];
  const c = new Map([["a", (b = [])]]); c.set("b", []); let r = ""; c.forEach((z) => { r += upper(z); }); return r;
}
function case29(): string {
  let b: string[] = [];
  const e = (b = []); b.push("x"); const t: string = Object.values({ a: e[0]! })[0]!; return t.toUpperCase();
}
function case30(): string {
  let b: string[] = [];
  const e = (b = []); b.push("x"); function g() { return e[0]!; } const m = { g }; const f: () => string = m.g; return f().toUpperCase();
}
function case31(w: boolean): string {
  type F = () => string; let q: F[] = []; const f = (q = []); q.push(() => "1"); const h = w ? f[0]! : () => "a"; return ["x"].map(h)[0]!.toUpperCase();
}
function case32(): string {
  const a = new A32(); (a.xs as string[]).push("x"); const t = (a as { readonly xs: readonly string[] }).xs[0]!; return t.toUpperCase();
}
function case33(): string {
  let o: SN[] = [];
  const e = (o = []); o.push(1); function g() { return e[0]!; } const m = { g }; const f: () => SN = m.g; return String(f());
}
function case34(): string {
  let o: SN[] = [];
  function f0() { return f1; } function f1() { return f2; } function f2() { return f0; } const e = (o = []); o.push(1); return String(typeof f0());
}
function case35(): string {
  let b: string[] = [];
  const e = (b = []); b.push("1"); function g() { return e[0]!; } const h = wrap(g).v; const t: string = h(); return t.toUpperCase();
}
function case36(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (o = []) }; function f(): string { c.x = (b = []); b.push("s"); const t: string = c.x[0]!; c.x = (o = []); return t.toUpperCase(); } f(); return f();
}
function case37(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; function f(k: boolean): string { const e = { x: (b = []) }; if (k) { e.x = (o = []); o.push(1); return ""; } b.push("z"); const t: string = e.x[0]!; return t.toUpperCase(); } f(true); return f(false);
}
function case38(): string {
  const a = new A38(true); return String(a.xs.length);
}
function case39(w: boolean): string {
  let b: string[] = [];
  const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : 5; if (typeof h === "number") return String(h + 1); return h;
}
function case40(w: boolean): string {
  let b: string[] = [];
  const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : 5; if (typeof h !== "number") return String(h + 1); return "";
}
function case41(w: boolean): string {
  let b: string[] = [];
  const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : c[0]! + 2; return String(h + 1);
}
function case42(): string {
  let b: string[] = [];
  const c = (b = []); b.push("s"); let k = c[0]! + 1; for (let i = 0; i < 2; i++) k += 1; return String(k + 1);
}
function case43(): string {
  let b: string[] = [];
  const c = (b = []); b.push("s"); const h = { v: c[0]! + 1 }; for (let i = 0; i < 2; i++) h.v = h.v + 1; return String(h.v);
}
function case44(): string {
  let b: string[] = [];
  const c = (b = []); b.push("s"); let k = c[0]! + 1; let j = k + 1; for (let i = 0; i < 2; i++) { k = j + 1; j = k + 1; } return String(k + 1);
}
function main(): string {
  check(1, case1(), "S");
  check(2, case2(), "S");
  check(3, case3(), "S");
  check(4, case4(), "S");
  check(5, case5(), "X");
  check(6, case6(), "Z2");
  check(7, case7(), "5");
  check(8, case8(), "S");
  check(9, case9(), "1");
  check(10, case10(), "0");
  check(11, case11(), "1");
  check(12, case12(true), "1");
  check(12, case12(false), "A");
  check(13, case13(true), "1");
  check(13, case13(false), "A");
  check(14, case14(true), "");
  check(14, case14(false), "A");
  check(15, case15(true), "111");
  check(15, case15(false), "A11");
  check(16, case16(true), "2");
  check(16, case16(false), "4");
  check(17, case17(true), "b1B1");
  check(17, case17(false), "a1A1");
  check(18, case18(), "S");
  check(19, case19(), "X");
  check(20, case20(), "X");
  check(21, case21(), "Q");
  check(22, case22(), "X");
  check(23, case23(), "1");
  check(24, case24(), "x1");
  check(25, case25(), "1");
  check(26, case26(), "");
  check(27, case27(), "");
  check(28, case28(), "");
  check(29, case29(), "X");
  check(30, case30(), "X");
  check(31, case31(true), "1");
  check(31, case31(false), "A");
  check(32, case32(), "X");
  check(33, case33(), "1");
  check(34, case34(), "function");
  check(35, case35(), "1");
  check(36, case36(), "S");
  check(37, case37(), "Z");
  check(38, case38(), "1");
  check(39, case39(true), "s1");
  check(39, case39(false), "6");
  check(40, case40(true), "s11");
  check(40, case40(false), "");
  check(41, case41(true), "s11");
  check(41, case41(false), "s21");
  check(42, case42(), "s1111");
  check(43, case43(), "s111");
  check(44, case44(), "s111111");
  return String(failed);
}
