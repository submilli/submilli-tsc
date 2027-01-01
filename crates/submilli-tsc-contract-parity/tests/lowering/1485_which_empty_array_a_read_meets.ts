// result: 0
// Which empty array a read meets, and what is done with it at a type that TypeScript inferred
// (PRF-416, D-2010 to D-2014): each program is one that tests/empty_uses.rs of the product
// accepts, with Node's result; and the casts that a `never` of TypeScript's proved, tested.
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
function tested(run: () => string): string {
  try {
    return run();
  } catch (e) {
    return e instanceof TypeError ? "TypeError" : "another";
  }
}
class A23 { xs = []; }
class A25 { static xs = []; }
class A26 { xs: string[] = []; }
function case1(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); const q: SN[] = c; c = (b = []); const p: string[] = c; q.push(1); return upper(p);
}
function case2(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); o.push(1); const q: SN = c[0]!; c = (b = []); b.push("a"); const p: string = c[0]!; return p.toUpperCase() + q;
}
function case3(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); try { c = (b = []); b.push("z"); } finally { o.push(1); } const t: string = c[0]!; return t.toUpperCase();
}
function case4(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); o.push(1); for (let i = 0; i < 2; i++) { c = (b = []); b.push("q"); const t: string = c[0]!; if (t === "x") return t; } return "";
}
function case5(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  function fail(): never { throw new Error("no"); } let c = (b = []); b.push("x"); if (!w && w) { c = (o = []); o.push(1); fail(); } const t: string = c[0]!; return t.toUpperCase();
}
function case6(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); o.push(1); const h = { v: (b = []) }; ({ v: c } = h); b.push("g"); const t: string = c[0]!; return t.toUpperCase();
}
function case7(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const k = (w ? "a" : "b") as K; let c = (o = []); o.push(1); switch (k) { case "a": c = (b = []); b.push("x"); break; case "b": c = (b = []); b.push("y"); break; } const t: string = c[0]!; return t.toUpperCase();
}
function case8(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = { x: [] }; (c.x as string[]).push("a"); const t: string = c.x[0]!; c = { x: [] }; (c.x as number[]).push(1); const n: number = c.x[0]!; return t.toUpperCase() + n.toFixed();
}
function case9(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); try { c = (b = []); b.push("x"); } catch { return ""; } const t: string = c[0]!; return t.toUpperCase();
}
function case10(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); try { try { c = (b = []); } finally { o.push(1); } } finally { b.push("x"); } const t: string = c[0]!; return t.toUpperCase();
}
function case11(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let r = ""; for (let c = (b = []), i = 0; i < 1; i++) { b.push("x"); const t: string = c[0]!; r += t.toUpperCase(); c = (b = []); } return r;
}
function case12(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (b = []); let d = (o = []); b.push("x"); o.push(1); [c, d] = [d, c]; const t: string = d[0]!; return t.toUpperCase();
}
function case13(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (b = []); let d = (b = []); b.push("x"); if (w) c = d; const t: string = d[0]!; return t.toUpperCase();
}
function case14(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c: string[] = (b = []); b.push("x"); if (w) c = []; const t: string = c[0] ?? "e"; return t.toUpperCase();
}
function case15(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); o.push(1); if (w) c = (b = []); b.push("x"); const t: SN = c[0]!; return String(t);
}
function case16(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); o.push(1); if (w) c = (b = []); b.push("x"); const q: readonly SN[] = c; return q.join();
}
function case18(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = { x: (o = []), y: 1 }; o.push(1); c = { x: (b = []), y: 2 }; b.push("z"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case19(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); o.push(1); c = (b = []); b.push("x"); const get = (): string => c[0]!; return get().toUpperCase();
}
function case20(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); (() => { c = (b = []); b.push("x"); })(); const t: string = c[0]!; return t.toUpperCase();
}
function case21(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); c = (b = []); b.push("x"); return (() => { const t: string = c[0]!; return t.toUpperCase(); })();
}
function case22(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (b = []); b.push("x"); function get(): string { const t: string = c[0]!; return t.toUpperCase(); } if (w) c = (b = []); b.push("x"); return get();
}
function case23(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const a = new A23(); (a.xs as string[]).push("q"); const t: string = a.xs[0]!; return t.toUpperCase();
}
function case24(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let r = ""; for (const c of [{ x: [] }]) { (c.x as string[]).push("z"); const t: string = c.x[0]!; r = t.toUpperCase(); } return r;
}
function case25(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  (A25.xs as string[]).push("i"); const t: string = A25.xs[0]!; return t.toUpperCase();
}
function case26(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const a = new A26(); a.xs.push("v"); const t: string = a.xs[0]!; return t.toUpperCase();
}
function case27(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let g: SN[] = []; return String(g.length);
}
function case28(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const k: { f: () => void } = { f: () => c[0]! }; k.f(); return "";
}
function case29(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("n"); const k: { f: () => string } = { f: () => c[0]! }; return k.f().toUpperCase();
}
function case30(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  function memo<T>(f: () => T): () => T { return f; } const c = (b = []); b.push("m"); const q: string = memo(() => c[0]!)(); return q.toUpperCase();
}
function case31(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return typeof h === "string" ? h.toUpperCase() : "n";
}
function case32(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return h.toString();
}
function case33(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: { v: SN }[] = []; const c = (q = []); q.push({ v: "k" }); const h = w ? c[0]! : { v: "a" as SN }; return String(h.v);
}
function case34(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as string[]).push("g"); const h = w ? c.x[0]! : "a"; return h.toUpperCase();
}
function case35(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: (string | string[])[] = []; const c = (q = []); q.push("ab"); const h = w ? c[0]! : "none"; return String(h.length);
}
function case36(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("i"); return [...c, "x"].map((x) => x.toUpperCase()).join();
}
function case37(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1, "a"); return [...c, "x"].filter((v) => typeof v === "string").map((x) => x.toUpperCase()).join();
}
function case38(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const all = [...c, "x"]; return all.sort().join() + all.indexOf("x") + all.includes("x") + all.length;
}
function case39(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const all = [...c, "x"]; return all.reduce((a, x) => a + String(x), "");
}
function case40(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const [t = "d"] = c; return String(t);
}
function case41(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let k: K[] = []; const c = (k = []); k.push("a"); const h = w ? c[0]! : "none"; return h.toUpperCase();
}
function case43(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const q = w ? c : b; q.push("z"); return upper(b);
}
function case44(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); const q = w ? [...c] : o; q.push(1); return upper(b);
}
function case45(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("i"); const q = [...c, "x"]; q.push("z"); q.unshift("y"); q.splice(1, 1, "u"); q[0] = "p"; return q.map((x) => x.toUpperCase()).join();
}
function case46(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("z"); const k: string = w ? "k" : "j"; const s: Record<string, string> = { [k]: c[0]! }; return s[k]!.toUpperCase();
}
function case47(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const k: string = w ? "k" : "j"; const s = { [k]: c[0]!, z: "a" }; return s.z.toUpperCase();
}
function case48(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("q"); function of<T>(...xs: T[]): T[] { return xs; } const q: string = of(...c)[0]!; return q.toUpperCase();
}
function case49(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("z"); const q: string[] = c.slice().concat(c); return upper(q);
}
function case50(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("z"); const q: string[] = c.toSpliced(0, 0, ...c).with(0, c[0]!); return upper(q);
}
function case51(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const t = c[0]! as string; return t.toUpperCase();
}
function case52(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push("x"); const t = c[0]! as string; return t.toUpperCase();
}
function case53(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const t = c as string[]; return upper(t);
}
function case54(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push("x"); const t = c as string[]; return upper(t);
}
function case55(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const q = { v: c[0]! }; return (q as { v: string }).v.toUpperCase();
}
function case56(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); return upper([...c] as string[]);
}
function case57(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); return c.map((x) => (x as string).toUpperCase()).join();
}
function case58(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as SN[]).push(1); return upper(c.x as string[]);
}
function case59(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; (c.x as string[]).push("x"); (c.x as string[]).push("y"); return upper(c.x as string[]);
}
function case60(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (b = []); b.push("x"); if (!w) c = (o = []); o.push(1); return upper(c as string[]);
}
function case61(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (b = []); b.push("x"); switch (String(w)) { default: break; case "q": return "q"; } const t: string = c[0]!; c = (b = []); return t.toUpperCase();
}
function case62(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let st = { items: [], n: 0 }; for (const k of [1,2]) { switch (k) { default: st.n++; break; case 2: st = { items: [], n: 5 }; } } return String(st.items.length + st.n);
}
function case63(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push("x"); let h = w ? c[0]! : "a"; if (w) h = "q"; switch (b.length) { default: break; case 2: return "q"; } return h.toString();
}
function case64(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (o = []); c = (b = []); b.push("x"); switch (b.length) { case 0: return "zero"; case 1: { const t: string = c[0]!; return t; } default: return ""; }
}
function case65(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = (b = []); if (w) c = (b = []); const n = b.length as number; switch (n) { case 0: return ""; case 1: return c[1] ?? ""; case 2: return c[2] ?? ""; case 3: return c[3] ?? ""; case 4: return "4"; case 5: return "5"; default: { const t: string = c[4] ?? ""; return t; } }
}
function case66(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  type U = {k:"a";v:string}|{k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); const h = w ? c[0]! : {k:"a" as const, v:"x"}; if (h.k === "a") return h.v.toUpperCase(); return "n";
}
function case67(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  type U = {k:"a";v:string}|{k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); const h = w ? c[0]! : {k:"a" as const, v:"x"}; switch (h.k) { case "a": return h.v.toUpperCase(); default: return "n"; }
}
function case68(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  type U = {k:"a";v:string}|{k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); let r = ""; for (const x of [...c, {k:"a" as const, v:"x"}]) if (x.k === "a") r += x.v.toUpperCase(); return r;
}
function case69(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  type U = {ok:true;v:string}|{ok:false;n:number}; let q: U[] = []; const c = (q = []); q.push({ok:false,n:1}); const h = w ? c[0]! : {ok:true as const, v:"x"}; if (h.ok) return h.v.toUpperCase(); return "n";
}
function case70(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  type U = {k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); const h = w ? c[0]! : {k:"a" as const, v:"x"}; if (h.k === "a") return h.v.toUpperCase(); return "n";
}
function case71(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); let h = w ? c[0]! : "none"; if (typeof h !== "string") h = "z"; return h.toUpperCase();
}
function case72(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); let h = w ? c[0]! : "none"; if (typeof h !== "string") h = "z"; const t: string = h; return t.toUpperCase();
}
function case73(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); let h = w ? c[0]! : "none"; if (typeof h === "number") h = String(h); return h.toUpperCase();
}
function case74(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: (string | undefined)[] = []; const c = (q = []); q.push(undefined); let h = w ? c[0] : "none"; h ??= "z"; return h.toUpperCase();
}
function case75(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: (string | undefined)[] = []; const c = (q = []); q.push(undefined); let h = w ? c[0] : "none"; if (h === undefined) h = "z"; return h.toUpperCase();
}
function case76(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: { v?: string }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: "a" }; h.v ??= "b"; return h.v.toUpperCase();
}
function case77(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: { v?: string }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: "a" }; if (!h.v) h.v = "b"; return h.v.toUpperCase();
}
function case78(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: { v?: string }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: "a" }; h.v = "b"; return h.v.toUpperCase();
}
function case79(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  let q: { v?: string[] }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: ["a"] }; h.v ??= []; h.v.push("x"); return h.v.join();
}
function case80(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "none" }; h.v = "s"; return h.v.toUpperCase();
}
function case81(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const all = [...c, "x"]; all[0] = "q"; return all[0].toUpperCase();
}
function case82(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const all = [...c, "x"]; if (all.every((x) => typeof x === "string")) return all[0]!.toUpperCase(); return "";
}
function case83(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("x"); const s: { f(): string } = { f() { return c[0]!; } }; return s.f().toUpperCase();
}
function case84(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const h = w ? ["q"] : c; const t = h as string[]; return upper(t);
}
function case85(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (o = []); o.push(1); const t = [...c, "a"] as string[]; return upper(t);
}
function case86(w: boolean): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = (b = []); b.push("x"); const h = w ? ["a"] : c; (h as string[]).push("z"); return upper(h as string[]);
}
function main(): string {
  check(1, case1(true), "");
  check(1, case1(false), "");
  check(2, case2(true), "A1");
  check(2, case2(false), "A1");
  check(3, case3(true), "Z");
  check(3, case3(false), "Z");
  check(4, case4(true), "");
  check(4, case4(false), "");
  check(5, case5(true), "X");
  check(5, case5(false), "X");
  check(6, case6(true), "G");
  check(6, case6(false), "G");
  check(7, case7(true), "X");
  check(7, case7(false), "Y");
  check(8, case8(true), "A1");
  check(8, case8(false), "A1");
  check(9, case9(true), "X");
  check(9, case9(false), "X");
  check(10, case10(true), "X");
  check(10, case10(false), "X");
  check(11, case11(true), "X");
  check(11, case11(false), "X");
  check(12, case12(true), "X");
  check(12, case12(false), "X");
  check(13, case13(true), "X");
  check(13, case13(false), "X");
  check(14, case14(true), "E");
  check(14, case14(false), "X");
  check(15, case15(true), "x");
  check(15, case15(false), "1");
  check(16, case16(true), "x");
  check(16, case16(false), "1");
  check(18, case18(true), "Z");
  check(18, case18(false), "Z");
  check(19, case19(true), "X");
  check(19, case19(false), "X");
  check(20, case20(true), "X");
  check(20, case20(false), "X");
  check(21, case21(true), "X");
  check(21, case21(false), "X");
  check(22, case22(true), "X");
  check(22, case22(false), "X");
  check(23, case23(true), "Q");
  check(23, case23(false), "Q");
  check(24, case24(true), "Z");
  check(24, case24(false), "Z");
  check(25, case25(true), "I");
  check(25, case25(false), "I");
  check(26, case26(true), "V");
  check(26, case26(false), "V");
  check(27, case27(true), "0");
  check(27, case27(false), "0");
  check(28, case28(true), "");
  check(28, case28(false), "");
  check(29, case29(true), "N");
  check(29, case29(false), "N");
  check(30, case30(true), "M");
  check(30, case30(false), "M");
  check(31, case31(true), "n");
  check(31, case31(false), "NONE");
  check(32, case32(true), "1");
  check(32, case32(false), "none");
  check(33, case33(true), "k");
  check(33, case33(false), "a");
  check(34, case34(true), "G");
  check(34, case34(false), "A");
  check(35, case35(true), "2");
  check(35, case35(false), "4");
  check(36, case36(true), "I,X");
  check(36, case36(false), "I,X");
  check(37, case37(true), "A,X");
  check(37, case37(false), "A,X");
  check(38, case38(true), "1,x1true2");
  check(38, case38(false), "1,x1true2");
  check(39, case39(true), "1x");
  check(39, case39(false), "1x");
  check(40, case40(true), "1");
  check(40, case40(false), "1");
  check(41, case41(true), "A");
  check(41, case41(false), "NONE");
  check(43, case43(true), "Z");
  check(43, case43(false), "Z");
  check(44, case44(true), "");
  check(44, case44(false), "");
  check(45, case45(true), "P,U,X,Z");
  check(45, case45(false), "P,U,X,Z");
  check(46, case46(true), "Z");
  check(46, case46(false), "Z");
  check(47, case47(true), "A");
  check(47, case47(false), "A");
  check(48, case48(true), "Q");
  check(48, case48(false), "Q");
  check(49, case49(true), "Z,Z");
  check(49, case49(false), "Z,Z");
  check(50, case50(true), "Z,Z");
  check(50, case50(false), "Z,Z");
  check(51, tested(() => case51(true)), "TypeError");
  check(51, tested(() => case51(false)), "TypeError");
  check(52, tested(() => case52(true)), "X");
  check(52, tested(() => case52(false)), "X");
  check(53, tested(() => case53(true)), "TypeError");
  check(53, tested(() => case53(false)), "TypeError");
  check(54, tested(() => case54(true)), "X");
  check(54, tested(() => case54(false)), "X");
  check(55, tested(() => case55(true)), "TypeError");
  check(55, tested(() => case55(false)), "TypeError");
  check(56, tested(() => case56(true)), "TypeError");
  check(56, tested(() => case56(false)), "TypeError");
  check(57, tested(() => case57(true)), "TypeError");
  check(57, tested(() => case57(false)), "TypeError");
  check(58, tested(() => case58(true)), "TypeError");
  check(58, tested(() => case58(false)), "TypeError");
  check(59, tested(() => case59(true)), "X,Y");
  check(59, tested(() => case59(false)), "X,Y");
  check(60, tested(() => case60(true)), "X");
  check(60, tested(() => case60(false)), "TypeError");
  check(61, case61(true), "X");
  check(61, case61(false), "X");
  check(62, case62(true), "5");
  check(62, case62(false), "5");
  check(63, case63(true), "q");
  check(63, case63(false), "a");
  check(64, case64(true), "x");
  check(64, case64(false), "x");
  check(65, case65(true), "");
  check(65, case65(false), "");
  check(66, case66(true), "n");
  check(66, case66(false), "X");
  check(67, case67(true), "n");
  check(67, case67(false), "X");
  check(68, case68(true), "X");
  check(68, case68(false), "X");
  check(69, case69(true), "n");
  check(69, case69(false), "X");
  check(70, case70(true), "n");
  check(70, case70(false), "X");
  check(71, case71(true), "Z");
  check(71, case71(false), "NONE");
  check(72, case72(true), "Z");
  check(72, case72(false), "NONE");
  check(73, case73(true), "1");
  check(73, case73(false), "NONE");
  check(74, case74(true), "Z");
  check(74, case74(false), "NONE");
  check(75, case75(true), "Z");
  check(75, case75(false), "NONE");
  check(76, case76(true), "B");
  check(76, case76(false), "A");
  check(77, case77(true), "B");
  check(77, case77(false), "A");
  check(78, case78(true), "B");
  check(78, case78(false), "B");
  check(79, case79(true), "x");
  check(79, case79(false), "a,x");
  check(80, case80(true), "S");
  check(80, case80(false), "S");
  check(81, case81(true), "Q");
  check(81, case81(false), "Q");
  check(82, case82(true), "");
  check(82, case82(false), "");
  check(83, case83(true), "X");
  check(83, case83(false), "X");
  check(84, tested(() => case84(true)), "Q");
  check(84, tested(() => case84(false)), "TypeError");
  check(85, tested(() => case85(true)), "TypeError");
  check(85, tested(() => case85(false)), "TypeError");
  check(86, tested(() => case86(true)), "A,Z");
  check(86, tested(() => case86(false)), "X,Z");
  return String(failed);
}
