// result: 0
// What a parameter, a call, a second name and the key of a `Map` give of an empty array (PRF-463,
// D-2177 to D-2180): each program is one that tests/given_containers.rs of the product accepts,
// with Node's result. (But those of `c.x[0] ?? "q"`, whose lowering is INT-546's, and one
// that gives an array a named member, which script 366 has.)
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
function id<X>(x: X): X {
  return x;
}
function wrap<X>(x: X): { v: X } {
  return { v: x };
}
function each<X>(xs: X[], f: (x: X) => void): void {
  for (const x of xs) f(x);
}
class A11 { m11 = [[]]; }
class A18 { m18 = [[]]; }
class A20 { m20 = [[]]; }
function case1(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [(b = [])]; const f = (e: typeof c): void => { e.push((b = [])); }; f(c); b.push("s"); const t: string = c[1]![0]!; return t.toUpperCase();
}
function case2(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [(b = [])]; each([c], (d) => { d.push((b = [])); }); b.push("s"); const t: string = c[1]![0]!; return t.toUpperCase();
}
function case3(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [(b = [])]; c["push"]((b = [])); b.push("s"); const t: string = c[1]![0]!; return t.toUpperCase();
}
function case4(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; const { assign } = Object; assign(c, { x: (b = []) }); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case5(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [(o = [])]; c.length = 0; c.push((o = [])); o.push(1); const t: string | number = c[0]![0]!; return String(t);
}
function case6(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; const d = { x: (o = []) }; const g = [d].concat([c]); g[0]!.x = (o = []); o.push(1); return String(g.length);
}
function case7(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const m = new Map([["a", [(b = []), (b = [])]]]); m.get("a")!.reverse(); b.push("s"); const t: string = m.get("a")![0]![0]!; return t.toUpperCase();
}
function case8(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [[]]; c.push([]); (c[1] as number[]).push(1); const t: number = c[1]![0]!; return String(t + 1);
}
function case9(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: [] }; const f = (k: boolean): string => { if (k) { c.x = []; (c.x as string[]).push("s"); return ""; } const t: string = c.x[0]!; return t.toUpperCase(); }; f(true); return f(false);
}
function case10(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const s = new Set([[]]); for (const v of s) (v as string[]).push("s"); for (const v of s) { const t: string = v[0]!; return t.toUpperCase(); } return "";
}
function case11(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const a = new A11(); a.m11.push((b = [])); (a.m11[0] as number[]).push(1); const t: number = a.m11[0]![0]!; return String(t + 1);
}
function case12(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = id([[]]); c.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; return String(t + 1);
}
function case13(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [...[[]]]; c.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; return String(t + 1);
}
function case14(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [[]]; c.push((b = [])); (c.at(0) as number[]).push(1); const t: number = c.at(0)![0]!; return String(t + 1);
}
function case15(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const f = (z: string[][][]): void => {}; const c = [[[]]]; const g = (z: typeof c): string => { z.push([(b = [])]); (z[0]![0] as number[]).push(1); const t: number = z[0]![0]![0]!; return String(t + 1); }; return g(c);
}
function case16(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = [[]]; const [p] = c; c.push((b = [])); (p as number[]).push(1); const t: number = p![0]!; return String(t + 1);
}
function case17(): string {
  let o: SN[] = [];
  let b: string[] = [];
  let c = [[]]; c.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; c = [[]]; return String(t + 1);
}
function case18(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const a = new A18(); a.m18.push((b = [])); a.m18.forEach((v, n) => { v.length + n; }); (a.m18[0] as number[]).push(1); const t: number = a.m18[0]![0]!; return String(t + 1);
}
function case19(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const c = { x: (b = []) }; const d = c; const e = c; e.x = (o = []); d.x = (b = []); o.push(1); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();
}
function case20(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const a = new A20(); a.m20.push((b = [])); const n = Object.values({ k: 1 }).length; (a.m20[0] as number[]).push(n); b.push("s"); const t: string = b[0]!; return t.toUpperCase();
}
function case21(): string {
  let o: SN[] = [];
  let b: string[] = [];
  const r = { text: new Map([["k", "v"]]), rows: [["a"]] }; const f = r.text.get("k")!.at(0); r.rows.push([]); const t: string = r.rows.at(0)!.at(0) ?? f ?? ""; return t.toUpperCase();
}
function main(): string {
  check(1, case1(), "S");
  check(2, case2(), "S");
  check(3, case3(), "S");
  check(4, case4(), "S");
  check(5, case5(), "1");
  check(6, case6(), "2");
  check(7, case7(), "S");
  check(8, case8(), "2");
  check(9, case9(), "S");
  check(10, case10(), "S");
  check(11, case11(), "2");
  check(12, case12(), "2");
  check(13, case13(), "2");
  check(14, case14(), "2");
  check(15, case15(), "2");
  check(16, case16(), "2");
  check(17, case17(), "2");
  check(18, case18(), "2");
  check(19, case19(), "S");
  check(20, case20(), "S");
  check(21, case21(), "A");
  return String(failed);
}
