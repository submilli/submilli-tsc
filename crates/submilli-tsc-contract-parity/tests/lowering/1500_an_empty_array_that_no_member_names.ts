// result: 0
// An empty array where no member or element names it (PRF-426, D-2082 to D-2088): each program is
// one that tests/empty_members.rs of the product accepts, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
type K = "a" | "b";
type SN = string | number;
function upper(xs: readonly string[]): string {
  return xs.map((x) => x.toUpperCase()).join();
}
function id<X>(x: X): X {
  return x;
}
class A { xs = []; n = 1; get ys() { return this.xs; } f() { return this.xs[0]!; } }
function case1(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; b.push("a"); const t: string = c.x[0]!; c.x = (o = []); o.push(1); return t.toUpperCase();
}
function case2(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as string[]).push("a"); const t: string = c.x[0]!; c.x = (o = []); o.push(1); return t.toUpperCase();
}
function case3(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (o = []) }; c.x = (b = []); b.push("a"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case4(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; c.x = (o = []); o.push(1); const t: SN = c.x[0]!; return String(t);
}
function case5(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []), y: (o = []) }; c.y = (o = []); o.push(1); b.push("a"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case6(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as SN[]).push("d"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case7(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as SN[]).push("d"); (c.x as SN[]).push(1); const t: SN = c.x[1]!; return String(t);
}
function case8(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return h + "x" + String(h === "none") + String(!h) + typeof h;
}
function case9(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push("5"); const h = w ? c[0]! : 2; return (+h).toFixed() + (-h).toFixed();
}
function case10(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; let r = "q"; r += h; const t: string = r; return t.toUpperCase();
}
function case11(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); let r = "q"; for (const x of c) r += x; return r.toUpperCase();
}
function case12(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: number[] = []; const c = (q = []); q.push(1); const h = (w ? c[0]! : 1) + 1; return (h * 2).toFixed();
}
function case13(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; let r = ""; if (typeof h === "string") for (const x of h) r += x; return r;
}
function case14(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push("5"); const h = w ? c[0]! : 2; return typeof h === "number" ? (h * 2).toFixed() : h;
}
function case15(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  type F = (x: string) => string; let q: F[] = []; const c = (q = []); q.push((x) => x.toUpperCase()); const h = w ? c[0]! : (x: string) => x; return h("a");
}
function case16(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  type Q = "a" | "b"; let q: Q[] = []; const c = (q = []); q.push("b"); const f = (x: never): string => x; const h = w ? c[0]! : "a"; if (h === "a") return h; if (h === "b") return h; return f(h);
}
function case17(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("x"); const t: string = id(c[0]!); return t;
}
function case18(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: (string | null)[] = []; const c = (q = []); q.push("z"); const h = w ? c[0] : "a"; return h?.toUpperCase() ?? "n";
}
function case19(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: ({ f: () => string } | null)[] = []; const c = (q = []); q.push({ f: () => "z" }); let h: { f: () => string } | null | undefined = null; h = w ? c[0] : { f: () => "d" }; return h?.f() ?? "n";
}
function case20(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: (string | null)[] = []; const c = (q = []); q.push(null); const h = c.length > 0 ? c[0] : "a"; return String(h);
}
function case21(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: (string | undefined)[] = []; const c = (q = []); q.push(undefined); const h = c.length > 0 ? c[0] : "a"; return String(h?.toUpperCase());
}
function case22(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { v: { x: (o = []) }, n: 1 }; const n = c.n; c.v.x = (b = []); b.push("a"); const xs = c.v.x; const t: string = c.v.x[0]!; return t.toUpperCase() + n + xs.length;
}
function case23(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = { x: (o = []) }; c = { x: (o = []) }; c.x = (b = []); b.push("a"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case24(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("x"); let h = w ? c[0]! : "s"; h += "x"; h += c[0]!; return h;
}
function case25(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let r = ""; [{ x: [] }].map((c) => { (c.x as string[]).push("a"); return c; }).map((c) => { const t: string = c.x[0]!; r += t.toUpperCase(); return t; }); return r;
}
function case26(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const e = (b = []); const q = w ? e : o; q["push"]("a"); [q[1]] = ["x"]; for (q[2] of ["a", "b"]) {} return upper(b);
}
function case27(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: (string | string[])[] = []; const c = (q = []); q.push("ab"); const h = w ? c[0]! : "none"; const { length: n } = h; return n.toFixed();
}
function case28(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const k = (w ? "a" : "b") as K; const c = (b = []); b.push("x"); const r: Partial<Record<"a" | "b", string>> = { [k]: c[0]! }; return (r.a ?? r.b ?? "").toUpperCase();
}
function case29(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push("x"); const d = [c[0]!]; const n: number = d.length; return n.toFixed();
}
function case30(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("x"); function g() { return c[0]!; } const f: () => string = g; const e = g as () => string; return f() + e();
}
function case31(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as string[]).push("x"); const g = () => c.x[0]!; const f = g as () => string; return f();
}
function case32(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("x"); const s: string | number = w ? c[0]! : "b"; const t: string = s; return t.toUpperCase();
}
function case33(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); let s: string | number = w ? c[0]! : "b"; s = "q"; const t: string = s; return t.toUpperCase();
}
function case34(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { v: { x: (b = []) } }; c.v = { x: (o = []) }; c.v.x = (b = []); b.push("s"); const t: string = c.v.x[0]!; return t.toUpperCase();
}
function case35(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("s"); return String(c[0]! + 1 + 1);
}
function case36(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("s"); const k = c[0]! + 1; return String(k + 1);
}
function case37(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("s"); let k = c[0]! + 1; k += 1; return String(k);
}
function case38(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("s"); return (c[0]! + c[0]! + 1).toString();
}
function case39(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("s"); return [1, 2].map((n) => c[0]! + n + n).join();
}
function case40(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let g: bigint[] = []; const c = (g = []); g.push(3n); return String(c[0]! * c[0]! * c[0]!);
}
function case41(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let g: number[] = []; const c = (g = []); g.push(3); return String(c[0]! * 2 - 1 * c[0]!);
}
function case42(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let g: bigint[] = []; const c = (g = []); g.push(3n); return String(Object.values({ a: c[0]! * c[0]! })[0]! * c[0]!);
}
function case43(w: boolean): string {
  const a = new A(); (a.xs as string[]).push("s"); const p: { readonly xs: readonly string[] } = a; return upper(p.xs);
}
function case44(w: boolean): string {
  const a = new A(); (a.xs as string[]).push("s"); const p: { readonly ys: readonly string[] } = a; return upper(p.ys);
}
function case45(w: boolean): string {
  const a = new A(); (a.xs as string[]).push("s"); const p: { f(): string } = a; return p.f().toUpperCase();
}
function case46(w: boolean): string {
  const a = new A(); (a.xs as string[]).push("s"); const p: { readonly v: { readonly xs: readonly string[] } } = { v: a }; return upper(p.v.xs);
}
function case47(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); const h = { v: c[0]! + 1 }; h.v += 1; return String(h.v);
}
function case48(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); const h = { v: { u: c[0]! + 1 } }; h.v.u += 1; return String(h.v.u);
}
function case49(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); let j; j = c[0]! + 1; j += 1; return String(j);
}
function case50(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); const g = (n = c[0]! + 1) => n + 1; return String(g());
}
function case51(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); return String(id(c[0]! + 1) + 1);
}
function case52(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); return [c[0]! + 1].map((n) => n + 1).join();
}
function case53(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); return [1, 2].reduce((a, n) => a + n, c[0]! + 1).toString();
}
function case54(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); const k = new Map([["a", c[0]! + 1]]); return String(k.get("a")! + 1);
}
function case55(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); const s = [c[0]! + 1].slice(); return String(s[0]! + 1);
}
function case56(): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); return String([[c[0]! + 1]].flat()[0]! + 1);
}
function main(): string {
  check(1, case1(true), "A");
  check(1, case1(false), "A");
  check(2, case2(true), "A");
  check(2, case2(false), "A");
  check(3, case3(true), "A");
  check(3, case3(false), "A");
  check(4, case4(true), "1");
  check(4, case4(false), "1");
  check(5, case5(true), "A");
  check(5, case5(false), "A");
  check(6, case6(true), "D");
  check(6, case6(false), "D");
  check(7, case7(true), "1");
  check(7, case7(false), "1");
  check(8, case8(true), "1xfalsefalsenumber");
  check(8, case8(false), "nonextruefalsestring");
  check(9, case9(true), "5-5");
  check(9, case9(false), "2-2");
  check(10, case10(true), "Q1");
  check(10, case10(false), "QNONE");
  check(11, case11(true), "Q1");
  check(11, case11(false), "Q1");
  check(12, case12(true), "4");
  check(12, case12(false), "4");
  check(13, case13(true), "");
  check(13, case13(false), "none");
  check(14, case14(true), "5");
  check(14, case14(false), "4");
  check(15, case15(true), "A");
  check(15, case15(false), "a");
  check(16, case16(true), "b");
  check(16, case16(false), "a");
  check(17, case17(true), "x");
  check(17, case17(false), "x");
  check(18, case18(true), "Z");
  check(18, case18(false), "A");
  check(19, case19(true), "z");
  check(19, case19(false), "d");
  check(20, case20(true), "null");
  check(20, case20(false), "null");
  check(21, case21(true), "undefined");
  check(21, case21(false), "undefined");
  check(22, case22(true), "A11");
  check(22, case22(false), "A11");
  check(23, case23(true), "A");
  check(23, case23(false), "A");
  check(24, case24(true), "xxx");
  check(24, case24(false), "sxx");
  check(25, case25(true), "A");
  check(25, case25(false), "A");
  check(26, case26(true), "A,X,B");
  check(26, case26(false), "");
  check(27, case27(true), "2");
  check(27, case27(false), "4");
  check(28, case28(true), "X");
  check(28, case28(false), "X");
  check(29, case29(true), "1");
  check(29, case29(false), "1");
  check(30, case30(true), "xx");
  check(30, case30(false), "xx");
  check(31, case31(true), "x");
  check(31, case31(false), "x");
  check(32, case32(true), "X");
  check(32, case32(false), "B");
  check(33, case33(true), "Q");
  check(33, case33(false), "Q");
  check(34, case34(true), "S");
  check(34, case34(false), "S");
  check(35, case35(true), "s11");
  check(35, case35(false), "s11");
  check(36, case36(true), "s11");
  check(36, case36(false), "s11");
  check(37, case37(true), "s11");
  check(37, case37(false), "s11");
  check(38, case38(true), "ss1");
  check(38, case38(false), "ss1");
  check(39, case39(true), "s11,s22");
  check(39, case39(false), "s11,s22");
  check(40, case40(true), "27");
  check(40, case40(false), "27");
  check(41, case41(true), "3");
  check(41, case41(false), "3");
  check(42, case42(true), "27");
  check(42, case42(false), "27");
  check(43, case43(true), "S");
  check(44, case44(true), "S");
  check(45, case45(true), "S");
  check(46, case46(true), "S");
  check(47, case47(), "x11");
  check(48, case48(), "x11");
  check(49, case49(), "x11");
  check(50, case50(), "x11");
  check(51, case51(), "x11");
  check(52, case52(), "x11");
  check(53, case53(), "x112");
  check(54, case54(), "x11");
  check(55, case55(), "x11");
  check(56, case56(), "x11");
  return String(failed);
}
