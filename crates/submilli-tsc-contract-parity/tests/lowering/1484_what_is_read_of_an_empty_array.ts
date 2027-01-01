// result: 0
// What is read of an empty array, at the type of who holds it (PRF-399, D-1987 to D-1992):
// what a place's type lets in is what an element, a method, a call or a callback gives. Each
// program is one that tests/empty_reads.rs of the product accepts, with Node's result.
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
function wrap<X>(x: X): { v: X } {
  return { v: x };
}
function each<X>(xs: X[], f: (x: X) => void): void {
  for (const x of xs) f(x);
}
function case1(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const t: SN = c[0]!; return String(t);
}
function case2(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); for (const x of c) { const t: SN = x; String(t); } return "";
}
function case3(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const t: number = c.length; return t.toFixed();
}
function case4(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const [t] = c; const u: SN | undefined = t; return String(u);
}
function case5(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const t: unknown = c[0]; return String(t);
}
function case6(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("a"); const t: SN = c[0]!; return String(t);
}
function case7(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); for (const x of c) { if (typeof x === "string") { const t: string = x; t.toUpperCase(); } } return "";
}
function case8(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const t: string = typeof c[0] === "string" ? c[0]! : ""; return t.toUpperCase();
}
function case9(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); for (const x of c) { switch (typeof x) { case "string": { const t: string = x; t.toUpperCase(); } } } return "";
}
function case10(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const t = c[0]!; if (typeof t !== "string") return ""; const u: string = t; return u.toUpperCase();
}
function case11(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let on: (string | null)[] = []; const c = (on = []); on.push(null); const t: string = c[0] ?? "a"; return t.toUpperCase();
}
function case12(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let on: (string | null)[] = []; const c = (on = []); on.push(null); for (const x of c) { if (x) { const t: string = x; t.toUpperCase(); } } return "";
}
function case13(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let ks: K[] = []; const c = (ks = []); ks.push("a"); for (const x of c) { if (x !== "a") { const t: "b" = x; String(t); } } return "";
}
function case14(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const d: string[] = c; b.push("a"); const t: string = c.pop()!; const u: string = c.at(0) ?? "z"; return t.toUpperCase() + u + d.join();
}
function case15(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("a"); const p: SN[] = c.slice(); p.push(1); return upper(b);
}
function case16(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const p: string[] = c.map((x) => String(x)); return upper(p);
}
function case17(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); return c.join("-").toUpperCase();
}
function case18(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let r: readonly string[] = []; const c = (r = []); const p: string[] = c.slice(); p.push("a"); return upper(p);
}
function case19(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); o.push("a"); const p: string[] = c.filter((x) => typeof x === "string"); return upper(p);
}
function case20(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); o.push("a"); const p: string[] = c.filter((x) => { return typeof x === "string"; }); return upper(p);
}
function case21(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); o.push("a"); const p: string[] = c.filter((x: SN): x is string => typeof x === "string"); return upper(p);
}
function case22(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); o.push("a"); const p: string = c.find((x) => typeof x === "string") ?? ""; return p.toUpperCase();
}
function case23(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let ks: K[] = []; const c = (ks = []); ks.push("a"); const is = (x: unknown): x is string => typeof x === "string"; const p: K[] = c.filter(is); return upper(p);
}
function case24(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let ns: number[] = []; const c = (ns = []); ns.push(1); const is = (x: unknown): x is string => typeof x === "string"; const p: string[] = c.filter(is); return upper(p);
}
function case25(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); const p: SN[] = id(c); o.push(1); return String(p[0]!);
}
function case26(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const p: string[] = id(c); b.push("a"); return upper(p);
}
function case27(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); return c.map((x: SN) => String(x)).join();
}
function case28(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const g = (x: SN) => String(x); return c.map(g).join();
}
function case29(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); return c.map((x) => String(x)).join() + String(c.some((x: SN) => typeof x === "string"));
}
function case30(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("a"); return c.map((x: SN) => String(x)).join();
}
function case31(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("a"); each(c, (x) => { const t: string = x; t.toUpperCase(); }); return "";
}
function case32(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push("a"); const p: string[] = c as string[]; return upper(p);
}
function case33(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push("a"); const p = c as string[]; return upper(p) + upper(c as string[]);
}
function case34(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); const p: unknown[] = c as unknown[]; o.push(1); return String(p.length);
}
function case35(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); (c as string[]).push("a"); return upper(b);
}
function case36(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as string[]).push("a"); const p: readonly string[] = c.x; return upper(p);
}
function case37(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); const n = c.length as number; return n.toFixed();
}
function case38(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const p: string[] = c.x; const q: string[] = c.x; q.push("a"); return upper(p);
}
function case39(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [], y: [] }; const p: string[] = c.x; const q: SN[] = c.y; q.push(1); return upper(p);
}
function case40(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const p: readonly string[] = c.x; const q: readonly number[] = c.x; return upper(p) + String(q);
}
function case41(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const p: readonly SN[] = c.x; const q: string[] = c.x; q.push("a"); return String(p);
}
function case42(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const f = (v: string[]) => v.length; const g = (v: SN[]) => v.length; return String(f(c.x) + g(c.x));
}
function case43(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q = c.x as SN[]; q.push("a"); for (const x of c.x) { if (typeof x === "string") { const t: string = x; t.toUpperCase(); } } return "";
}
function case44(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const make = () => ({ x: [] }); const p: string[] = make().x; const q: SN[] = make().x; q.push(1); return upper(p);
}
function case45(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const make = () => { const c = { x: [] }; return c; }; const p: string[] = make().x; const q: SN[] = make().x; q.push(1); return upper(p);
}
function case46(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const p: string[] = [...c.x]; const q: SN[] = [...c.x]; q.push(1); return upper(p);
}
function case47(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const n: number[] = c.x; n.push(1); for (const x of Array.from(c.x)) { const t: SN = x; String(t); } return "";
}
function case48(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); c = (b = []); const p: readonly SN[] = c; o.push(1); b.push("a"); return String(p);
}
function case49(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); c = (o = []); const p: SN[] = c; o.push(1); return String(p[0]!);
}
function case50(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const run = (f: () => void): void => { f(); }; run(() => (o = [])); const c = (o = []); o.push(1); run(() => c); run(() => c[0]); run(() => c.slice()); return String(w);
}
function case51(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const p = c.x as string[]; const f: () => void = () => c.x; f(); return upper(p);
}
function case52(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const h: { a: () => void; b?: () => unknown } = { a: () => (o = []), b: () => (o = []) }; h.a(); const hs: (() => void)[] = [() => (o = [])]; hs.forEach((f) => f()); return String(w);
}
function case53(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); const a: object = c; const u: unknown[] = c.slice(); const l: { length: number } = c; return String(a) + String(u) + String(l.length);
}
function case54(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let cache: SN[] | null = null; const get = () => cache ?? (cache = []); const p: SN[] = get(); p.push(1); const x: SN = get()[0]!; return String(x);
}
function case55(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); return upper(c.reduce((all: string[], x) => { all.push(String(x)); return all; }, []));
}
function case56(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const h = c.length > 0 ? c[0]! : "none"; const t: SN = h; return String(t);
}
function case57(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const r = [...c, "a"]; const p: SN[] = r; return String(p.length);
}
function case58(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const y = c.at(-1) ?? null; const t: SN | null = y; return String(t);
}
function case59(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const f = () => { if (w) return c[0]; return "a"; }; return String(f());
}
function case60(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const all = [c, [1]]; return String(all.length);
}
function case61(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const s = c.pop(); const t: SN | undefined = s; return String(t);
}
function case62(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const s = c.find((x) => typeof x === "number"); return String(s);
}
function case63(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const s = c.x.pop(); const t = c.x as string[]; t.push("a"); return String(s) + upper(t);
}
function case64(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const q: SN[] = c.map((x) => w ? x : 0); return String(q.length);
}
function case65(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let ns: string[] = []; const c = (ns = []); ns.push("a"); const q: SN[][] = c.map((x) => [x, 1]); return String(q.length);
}
function case66(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const q: SN[] = [0].map((i) => i < c.length ? c[i]! : i); return String(q);
}
function case67(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const given = (): { z?: string[] } => ({}); const c = (b = []); const { z = c } = given(); z.push("a"); return upper(b);
}
function case68(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const { z = c.pop() } = { z: undefined }; const { v = c } = { v: [] }; const q: SN[] = v; return String(z) + String(q);
}
function case69(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1, 2); let n = 0; let s = c.pop(); while (s !== undefined) { n++; s = c.pop(); } return String(n);
}
function case70(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const k = { p: c.pop() }; k.p = c.pop(); const l = [c.pop()]; l.push(c.pop()); l[0] = c.pop(); return String(k.p) + String(l);
}
function case71(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const f = (x = c.pop()) => x; const g = () => c.pop(); let s = g(); s = g(); return String(f(c.pop())) + String(s);
}
function case72(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; let s = c.x.pop(); s = c.x.pop(); const q = c.x as SN[]; q.push(1); return String(s) + String(q);
}
function case73(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const given = (): { v?: number } => ({}); const c = (o = []); o.push("a"); const { v = c[0]! } = given(); const [z = c[0] ?? "a"] = b; return String(v) + String(z);
}
function case74(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); let s = w ? c.pop() : null; s = c.pop(); return String(s);
}
function case75(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const l = [c.length > 0 ? c[0]! : "none"]; const r = id(l).concat(l); l.push(c[0]!); l[0] = c[0]!; return String(r) + String(l);
}
function case76(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const pair = <T,>(x: T, y: T): { x: T; y: T } => ({ x, y }); const c = (o = []); o.push(2); const p = pair(c[0]!, 1); const q = pair(p, p); const r = [id(p)]; r.push(p); const m = new Map([["k", p]]); m.set("j", p); return String(q.x.x) + String(r.length) + String(m.size);
}
function case77(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); let h = c.length > 0 ? c[0]! : "none"; h = c[0]!; const k = { v: c.length > 0 ? c[0]! : "a" }; k.v = c[0]!; [h] = [c[0]!]; for (h of c) { } return String(h) + String(k.v);
}
function case78(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const or = <T,>(a: T | undefined, d: T): T => a ?? d; const t: SN = or(c[0], "a"); return String(t);
}
function case79(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const eq = <T,>(a: T, d: T): boolean => a === d; return String(eq(c[0]!, 1)) + String(eq(c, [2]));
}
function case80(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const con = <A,>(a: readonly A[], z: readonly A[]): A[] => [...a, ...z]; return String(con(c, ["a"]).length) + String(con(c, o).length);
}
function case81(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const mapv = <A, B>(a: readonly A[], f: (a: A) => B): B[] => a.map(f); const k: (SN | null)[] = mapv(c, (x) => w ? x : null); return String(k.length);
}
function case82(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); const pair = <X, Y>(x: X, y: Y): { a: X; b: Y } => ({ a: x, b: y }); const p = pair(c, c); const r: SN[] = p.a; const q: SN[] = p.b; o.push(1); return String(r) + String(q);
}
function case83(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); const d = (b = []); const pair = <X, Y>(x: X, y: Y): [X, Y] => [x, y]; const [p, q] = pair(c, d); const r: SN[] = p; const s: string[] = q; r.push(1); s.push("a"); return String(o) + upper(b);
}
function case84(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [(o = []), (b = [])] as const; const r: SN[] = id(c)[0]; r.push(1); return String(o);
}
function case85(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const set = <T,>(f: (p: T) => T, v: T): T => f(v); const r: SN[] = set((p) => { const c = (o = []); return c; }, o); r.push(1); return String(r);
}
function case86(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const both = <T,>(x: T[], y: T[]): void => { y.push(...x); }; const c = (o = []); o.push(1); both(c, ["a"]); return String(c);
}
function case87(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const both = <T,>(x: T[], y: T[]): void => { y.push(...x); }; const c = (o = []); o.push(1); const q: SN[] = ["a"]; both(c, q); return String(q);
}
function case88(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const count = <T,>(x: readonly T[], y: readonly T[]): number => x.length + y.length; const c = (o = []); o.push(1); return String(count(c, b));
}
function case89(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const add = <T,>(x: T[], v: T): T[] => { x.push(v); return x; }; const c = (o = []); o.push(1); return String(add(["a"], c[0]!));
}
function case90(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const or = <T,>(x: T | undefined, f: () => T): T => x ?? f(); const c = (o = []); o.push(1); const t: SN = or(c[0], () => "a"); return String(t);
}
function case91(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const count = <T,>(a: T, ...r: readonly T[]): number => r.length + (r[0] === a ? 1 : 0); const c = (o = []); o.push(1); return String(count(c[0]!, ...[1, 2]));
}
function case92(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const use = <T,>(a: T, d: T, f: (x: T) => void): void => { f(a); f(d); }; const c = (o = []); o.push(1); use(c[0]!, "a", (x: SN) => String(x)); use(c, ["a"], () => String(1)); return String(c);
}
function case93(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const use = <T, R>(a: T | undefined, d: T, f: (t: T) => R): R => f(a ?? d); const c = (o = []); o.push(1); return use(c[0], "a", (x) => String(x)) + String(use(c[0], "a", (x) => x !== null));
}
function case94(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c.x, "a"); for (const z of Array.from(c.x)) { const t: string = z; t.toUpperCase(); } return "";
}
function case95(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c.x, { id: 1 }); return String(c.x.length);
}
function case96(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c.x, 1); for (const z of Array.from(c.x)) { const t: SN = z; String(t); } return "";
}
function case97(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q = c.x as SN[]; q.push(1); for (const x of c.x) { if (typeof x === "string") { const s: string = x; s.toUpperCase(); } } return "";
}
function case98(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q = c.x as SN[]; q.push(1); const s: string[] = c.x.filter((x) => typeof x === "string"); return upper(s);
}
function case99(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q = c.x as (string | null)[]; q.push(null); const s: string = c.x[0] ?? "a"; return s.toUpperCase();
}
function case100(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const run = (): void => { for (const x of c.x) { if (typeof x === "string") { const s: string = x; s.toUpperCase(); } } }; const q = c.x as SN[]; q.push(1); run(); return "";
}
function case101(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const c = { x: [] }; const run = (): void => { for (const v of c.x) { if (v !== "none") { act(v); } } }; const all = c.x as ("on" | "off" | "none")[]; all.push("none", "on"); run(); return String(all);
}
function case102(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const none = "none"; const c = { x: [] }; const run = (): void => { for (const v of c.x) { const is = v === none; if (!is) { act(v); } } }; const all = c.x as ("on" | "off" | "none")[]; all.push("none", "on"); run(); return String(all);
}
function case103(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const c = { x: [] }; const run = (): void => { for (const v of c.x) { switch (v) { case "none": break; default: { act(v); } } } }; const all = c.x as ("on" | "off" | "none")[]; all.push("none", "on"); run(); return String(all);
}
function case104(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const run = (): void => { for (const v of c.x) { const f = (): string => { if (v !== 5) { const t: string = v; return t.toUpperCase(); } return ""; }; f(); } }; const all = c.x as ("on" | 5)[]; all.push(5, "on"); run(); return String(all);
}
function case105(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const c = { x: [] }; const run = (): void => { const q: ("on" | "off")[] = c.x.filter((v) => v !== "none"); q.forEach(act); }; const all = c.x as ("on" | "off" | "none")[]; all.push("none", "on"); run(); return String(all);
}
function case106(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q: SN[] = c.x; q.push(1); for (const x of Array.from(c.x)) { if (typeof x === "string") { const s: string = x; s.toUpperCase(); } } return "";
}
function case107(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q = c.x as number[]; q.push(1); for (const x of c.x) { if (typeof x === "string") { const s: string = x; s.toUpperCase(); } } return "";
}
function case108(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const p = c.x as string[]; const q: readonly SN[] = wrap(c.x.concat()).v; return String(q) + upper(p);
}
function case109(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const k = { ...wrap(c.slice()) }; const q: SN[] = k.v; q.push(1); return upper(b);
}
function case110(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q = c.x as SN[]; const d: { readonly x: readonly SN[] } = id(c); q.push(1); return String(d.x);
}
function case111(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q = c.x as SN[]; const d: { readonly v: { readonly x: readonly SN[] } } = wrap(c); q.push(1); return String(d.v.x);
}
function case112(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as number[]).push(1); const q = c.x.filter((v) => typeof v === "string") as string[]; return upper(q);
}
function case113(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const q = c.x.filter((v) => typeof v === "string") as string[]; (c.x as number[]).push(1); return upper(q);
}
function case114(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const n: readonly number[] = c.x; const q = c.x.filter((v) => typeof v === "string") as string[]; return String(n) + upper(q);
}
function case115(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as number[]).push(1); const q = c.x.filter((v) => v === "a") as "a"[]; return upper(q);
}
function case116(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const k = { x: (b = []) }; const f = (): string[] => (c); f().push("a"); return upper(c);
}
function case117(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const k = { x: (b = []) }; const f = (): string[] => w ? c : []; f().push("a"); return upper(c);
}
function case118(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const k = { x: (b = []) }; const f = (): string[] => c satisfies string[]; f().push("a"); return upper(c);
}
function case119(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const k = { x: (b = []) }; const f = (): readonly SN[] => (c); return String(f());
}
function case120(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const k = { x: (b = []) }; const f = (): { readonly x: readonly SN[] } => ({ x: c }); return String(f().x);
}
function case121(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let r: readonly SN[] = []; let n: number[] = []; const c = (n = (r = [])); n.push(1); for (const z of c) { const q: number = z; q.toFixed(); } return String(r);
}
function case122(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let os: ({ a: string } | undefined)[] = []; const c = (os = []); os.push(undefined); const q: { a: string }[] = c.filter((x) => x !== undefined); return String(q.length);
}
function case123(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let os: (string | undefined)[] = []; const c = (os = []); os.push(undefined); const q: string[] = c.filter((x) => x !== undefined); return upper(q);
}
function case124(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); for (const e of c.keys()) { const t: number = e; t.toFixed(); } return "";
}
function main(): string {
  check(1, case1(true), "1");
  check(2, case2(true), "");
  check(3, case3(true), "1");
  check(4, case4(true), "1");
  check(5, case5(true), "1");
  check(6, case6(true), "a");
  check(7, case7(true), "");
  check(8, case8(true), "");
  check(9, case9(true), "");
  check(10, case10(true), "");
  check(11, case11(true), "A");
  check(12, case12(true), "");
  check(13, case13(true), "");
  check(14, case14(true), "Az");
  check(15, case15(true), "A");
  check(16, case16(true), "1");
  check(17, case17(true), "1");
  check(18, case18(true), "A");
  check(19, case19(true), "A");
  check(20, case20(true), "A");
  check(21, case21(true), "A");
  check(22, case22(true), "A");
  check(23, case23(true), "A");
  check(24, case24(true), "");
  check(25, case25(true), "1");
  check(26, case26(true), "A");
  check(27, case27(true), "1");
  check(28, case28(true), "1");
  check(29, case29(true), "1false");
  check(30, case30(true), "a");
  check(31, case31(true), "");
  check(32, case32(true), "A");
  check(33, case33(true), "AA");
  check(34, case34(true), "1");
  check(35, case35(true), "A");
  check(36, case36(true), "A");
  check(37, case37(true), "0");
  check(38, case38(true), "A");
  check(39, case39(true), "");
  check(40, case40(true), "");
  check(41, case41(true), "a");
  check(42, case42(true), "0");
  check(43, case43(true), "");
  check(44, case44(true), "");
  check(45, case45(true), "");
  check(46, case46(true), "");
  check(47, case47(true), "");
  check(48, case48(true), "a");
  check(49, case49(true), "1");
  check(50, case50(true), "true");
  check(51, case51(true), "");
  check(52, case52(true), "true");
  check(53, case53(true), "0");
  check(54, case54(true), "1");
  check(55, case55(true), "1");
  check(56, case56(true), "1");
  check(57, case57(true), "2");
  check(58, case58(true), "1");
  check(59, case59(true), "1");
  check(60, case60(true), "2");
  check(61, case61(true), "1");
  check(62, case62(true), "1");
  check(63, case63(true), "undefinedA");
  check(64, case64(true), "1");
  check(65, case65(true), "1");
  check(66, case66(true), "1");
  check(67, case67(true), "A");
  check(68, case68(true), "1");
  check(69, case69(true), "2");
  check(70, case70(true), "undefined,");
  check(71, case71(true), "undefinedundefined");
  check(72, case72(true), "undefined1");
  check(73, case73(true), "aa");
  check(74, case74(true), "undefined");
  check(75, case75(true), "1,11,1");
  check(76, case76(true), "222");
  check(77, case77(true), "11");
  check(78, case78(true), "1");
  check(79, case79(true), "truefalse");
  check(80, case80(true), "22");
  check(81, case81(true), "1");
  check(82, case82(true), "11");
  check(83, case83(true), "1A");
  check(84, case84(true), "1");
  check(85, case85(true), "1");
  check(86, case86(true), "1");
  check(87, case87(true), "a,1");
  check(88, case88(true), "1");
  check(89, case89(true), "a,1");
  check(90, case90(true), "1");
  check(91, case91(true), "3");
  check(92, case92(true), "1");
  check(93, case93(true), "1true");
  check(94, case94(true), "");
  check(95, case95(true), "1");
  check(96, case96(true), "");
  check(97, case97(true), "");
  check(98, case98(true), "");
  check(99, case99(true), "A");
  check(100, case100(true), "");
  check(101, case101(true), "none,on");
  check(102, case102(true), "none,on");
  check(103, case103(true), "none,on");
  check(104, case104(true), "5,on");
  check(105, case105(true), "none,on");
  check(106, case106(true), "");
  check(107, case107(true), "");
  check(108, case108(true), "");
  check(109, case109(true), "");
  check(110, case110(true), "1");
  check(111, case111(true), "1");
  check(112, case112(true), "");
  check(113, case113(true), "");
  check(114, case114(true), "");
  check(115, case115(true), "");
  check(116, case116(true), "A");
  check(117, case117(true), "A");
  check(118, case118(true), "A");
  check(119, case119(true), "");
  check(120, case120(true), "");
  check(121, case121(true), "1");
  check(122, case122(true), "0");
  check(123, case123(true), "");
  check(124, case124(true), "");
  return String(failed);
}
