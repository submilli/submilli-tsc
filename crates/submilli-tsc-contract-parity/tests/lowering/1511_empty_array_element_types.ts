// result: 0
// The elements of an empty array that TypeScript types `never`, where the back end reads a value by
// the type of the tree (INT-574, I-3986, I-3779, D-2198 to D-2200): each with Node's result.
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
function case1(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return `${h}`;
}
function case2(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return `<${h}>${h}` + `${h}`.length;
}
function case3(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); return `${c[0]!}${c[0]}`;
}
function case4(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = { a: w ? c[0]! : "none" }; const { a } = h; return `${h.a}${a}`;
}
function case5(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const g = () => `${h}`; return g();
}
function case6(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push(null); const h = w ? c[0] : "a"; return `${h}`;
}
function case7(w: boolean): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); const u: string = Object.fromEntries([["a", c[0]!]])["a"]!; return u;
}
function case8(w: boolean): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); const r = Object.fromEntries([["a", c[0]!]]); return String(r.a) + String(r["zz"]) + String(r["zz"] ?? "d") + Object.keys(r).join();
}
function case9(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const r = Object.fromEntries([["a", h]]); return String(r["a"]) + String(r.a) + `${r["a"]}` + (r["a"] === h);
}
function case10(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const r = Object.fromEntries([["a", h]]); return String(r["zz"] ?? "d") + String(r["zz"]?.toString()) + String(r["zz"] === undefined);
}
function case11(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const r = Object.fromEntries([["a", h]]); return String(r["a"]) + Object.keys(r).join() + Object.values(r).map((x) => String(x)).join();
}
function case12(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const r = Object.fromEntries([["a", { v: h }]]); return String(r["a"]!.v) + String(r["b"]?.v);
}
function case13(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const { a } = Object.fromEntries([["a", h]]); return String(a);
}
function case14(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const { a: x = "d", b: y = "e" } = Object.fromEntries([["a", h]]); return String(x) + String(y);
}
function case15(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const { a: { v } } = { ...Object.fromEntries([["a", { v: h }]]), a: { v: h } }; return String(v);
}
function case16(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; let y = h; ({ a: y } = Object.fromEntries([["a", h]])); return String(y);
}
function case17(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const r = { a: h, b: h }; let s = ""; for (const k of ["a", "b"] as const) s += String(r[k]); return s;
}
function case18(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const r = Object.groupBy([h], () => "k"); return String(r["k"]![0]);
}
function case19(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push(null); const h = w ? c[0] : "a"; const r = Object.fromEntries([["a", h]]); return String(r["a"]) + String(r.a);
}
function case20(w: boolean): string {
  let k: K[] = [];
  const c = (k = []); k.push("a"); const m: Record<K, number> = { a: 1, b: 2 }; let n = 0; for (const x of c) n += m[x]; return String(n);
}
function case21(w: boolean): string {
  let k: K[] = [];
  const c = (k = []); k.push("b"); const m: Record<K, number> = { a: 1, b: 2 }; const x = w ? c[0]! : "a"; m[x] = 5; return JSON.stringify(m) + String(x in m);
}
function case22(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const m: Record<string, number> = { "1": 7 }; const n = { [h]: 3 }; return String(m[h] ?? 0) + JSON.stringify(n);
}
function case23(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const m: Record<string, number> = { "1": 7 }; m[h] = 8; return JSON.stringify(m) + String(h in m);
}
function case24(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push(null); const h = c.length > 0 ? c[0] : "a"; return String(h?.toUpperCase());
}
function case25(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push(null); const h = w ? c[0] : "a"; return String(h?.toUpperCase().length) + String(h?.[0]) + `${h?.trim()}`;
}
function case26(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push(null); const h = w ? c[0] : "a"; return String(h?.toUpperCase()?.length) + String(h?.toUpperCase() ?? "n") + (h?.length === undefined);
}
function case27(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push("x"); const h = w ? c[0] : "a"; return String(h?.toUpperCase());
}
function case28(w: boolean): string {
  let f: ((() => string) | null)[] = [];
  const c = (f = []); f.push(null); const h = w ? c[0] : () => "a"; return String(h?.());
}
function case29(w: boolean): string {
  let f: ((() => string) | null)[] = [];
  const c = (f = []); f.push(null); const h = { f: w ? c[0] : () => "a" }; return String(h.f?.());
}
function case30(w: boolean): string {
  let f: ((() => string) | null)[] = [];
  const c = (f = []); f.push(() => "f"); const h = w ? c[0] : () => "a"; return String(h?.());
}
function case31(w: boolean): string {
  let v: ({ n: number } | undefined)[] = [];
  const c = (v = []); v.push(undefined); const h = w ? c[0] : { n: 1 }; return String(h?.n) + String(h?.n.toFixed(1));
}
function case32(w: boolean): string {
  let v: ({ n: number } | undefined)[] = [];
  const c = (v = []); v.push({ n: 3 }); const h = w ? c[0] : { n: 1 }; return String(h?.n);
}
function case33(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push(null); let h = w ? c[0] : "a"; if (h?.length) return "y"; return "n" + String(h);
}
function case34(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); try { throw c[0]!; } catch (e) { return "caught"; }
}
function case35(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push(null); const h = w ? c[0] : "a"; const g = () => String(h?.toString()); return g();
}
function case36(w: boolean): string {
  let q: (string | null)[] = [];
  const c = (q = []); q.push(null); const h = w ? c[0] : "a"; const t = h?.trim(); return JSON.stringify([t]) + typeof t;
}
function case37(w: boolean): string {
  let b: string[] = [];
  const c = (b = []); b.push("x"); const h = w ? c[0]! : "y"; const { zz } = Object.fromEntries([["a", h]]); return String(zz ?? "d") + typeof zz + String(zz === undefined);
}
function case38(w: boolean): string {
  let e: (Error | string)[] = [];
  const c = (e = []); e.push("boo"); const x = w ? c[0]! : new Error("m"); try { throw x; } catch (e) { return "caught"; }
}
function case39(w: boolean): string {

  const z = { x: [] }; (z.x as SN[]).push(1); const h = w ? z.x[0]! : "a"; const r = Object.fromEntries([["a", h]]); return `${h}` + String(r["a"]);
}
function case40(w: boolean): string {
  let u: (string | undefined)[] = [];
  const c = (u = []); u.push(undefined); const h = w ? c[0] : "a"; let y = h; ({ a: y } = Object.fromEntries([["a", h]])); return String(y) + String({ a: h, b: h }[w ? "a" : "b"]);
}
function case41(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "a"; const r = Object.fromEntries([["a", h]]); return String(new Map([["k", r]]).get("k")!["a"]) + String([r].at(0)?.["a"]);
}
function case42(w: boolean): string {
  let q: ({ v: number } | null)[] = [];
  const d = (q = []); q.push(null); const t = w ? d[0] : { v: 1 }; return String(new Map([["k", t]]).get("k")?.v) + String([t].at(0)?.v);
}
function case43(w: boolean): string {
  let o: SN[] = [];
  const c = (o = []); o.push(1); const h = w ? c[0]! : "a"; const r = Object.fromEntries([["a", h]]); const { a: [x] } = Object.fromEntries([["a", [h]]]); return `${x}`;
}
function case44(w: boolean): string {
  const z = { x: [] }; if (w) { (z.x as SN[]).push(3); } return `${z.x[0] ?? "z"}`;
}
function case45(w: boolean): string {
  let q: ({ v: number } | null)[] = [];
  const c = (q = []); if (w) { q.push(null); } return String((c.length < 2 ? c[0] : { v: 1 })?.v ?? 7);
}
function case46(w: boolean): string {
  const z = { x: [] }; if (w) { (z.x as SN[]).push(3); } try { throw z.x[0] ?? new Error("m"); } catch (e) { return "caught"; }
}
function main(): number {
  check(11, case1(true), "1");
  check(10, case1(false), "none");
  check(21, case2(true), "<1>11");
  check(20, case2(false), "<none>none4");
  check(31, case3(true), "11");
  check(30, case3(false), "11");
  check(41, case4(true), "11");
  check(40, case4(false), "nonenone");
  check(51, case5(true), "1");
  check(50, case5(false), "none");
  check(61, case6(true), "null");
  check(60, case6(false), "a");
  check(71, case7(true), "x");
  check(70, case7(false), "x");
  check(81, case8(true), "xundefinedda");
  check(80, case8(false), "xundefinedda");
  check(91, case9(true), "111true");
  check(90, case9(false), "nonenonenonetrue");
  check(101, case10(true), "dundefinedtrue");
  check(100, case10(false), "dundefinedtrue");
  check(111, case11(true), "1a1");
  check(110, case11(false), "noneanone");
  check(121, case12(true), "1undefined");
  check(120, case12(false), "noneundefined");
  check(131, case13(true), "1");
  check(130, case13(false), "none");
  check(141, case14(true), "1e");
  check(140, case14(false), "nonee");
  check(151, case15(true), "1");
  check(150, case15(false), "none");
  check(161, case16(true), "1");
  check(160, case16(false), "none");
  check(171, case17(true), "11");
  check(170, case17(false), "nonenone");
  check(181, case18(true), "1");
  check(180, case18(false), "none");
  check(191, case19(true), "nullnull");
  check(190, case19(false), "aa");
  check(201, case20(true), "1");
  check(200, case20(false), "1");
  check(211, case21(true), "{\"a\":1,\"b\":5}true");
  check(210, case21(false), "{\"a\":5,\"b\":2}true");
  check(221, case22(true), "7{\"1\":3}");
  check(220, case22(false), "0{\"none\":3}");
  check(231, case23(true), "{\"1\":8}true");
  check(230, case23(false), "{\"1\":7,\"none\":8}true");
  check(241, case24(true), "undefined");
  check(240, case24(false), "undefined");
  check(251, case25(true), "undefinedundefinedundefined");
  check(250, case25(false), "1aa");
  check(261, case26(true), "undefinedntrue");
  check(260, case26(false), "1Afalse");
  check(271, case27(true), "X");
  check(270, case27(false), "A");
  check(281, case28(true), "undefined");
  check(280, case28(false), "a");
  check(291, case29(true), "undefined");
  check(290, case29(false), "a");
  check(301, case30(true), "f");
  check(300, case30(false), "a");
  check(311, case31(true), "undefinedundefined");
  check(310, case31(false), "11.0");
  check(321, case32(true), "3");
  check(320, case32(false), "1");
  check(331, case33(true), "nnull");
  check(330, case33(false), "y");
  check(341, case34(true), "caught");
  check(340, case34(false), "caught");
  check(351, case35(true), "undefined");
  check(350, case35(false), "a");
  check(361, case36(true), "[null]undefined");
  check(360, case36(false), "[\"a\"]string");
  check(371, case37(true), "dundefinedtrue");
  check(370, case37(false), "dundefinedtrue");
  check(381, case38(true), "caught");
  check(380, case38(false), "caught");
  check(391, case39(true), "11");
  check(390, case39(false), "aa");
  check(401, case40(true), "undefinedundefined");
  check(400, case40(false), "aa");
  check(411, case41(true), "11");
  check(410, case41(false), "aa");
  check(421, case42(true), "undefinedundefined");
  check(420, case42(false), "11");
  check(431, case43(true), "1");
  check(430, case43(false), "a");
  check(441, case44(true), "3");
  check(440, case44(false), "z");
  check(451, case45(true), "7");
  check(450, case45(false), "7");
  check(461, case46(true), "caught");
  check(460, case46(false), "caught");
  return failed;
}
