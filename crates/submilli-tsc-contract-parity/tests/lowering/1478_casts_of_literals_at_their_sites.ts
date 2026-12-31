// result: 0
// A cast of a literal, held at its site alone (PRF-368, D-1882 to D-1884): what is
// written through the wider type is what is read there. Each program is one that
// tests/cast_literals.rs of the product accepts, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
// Issue.
function case1(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f({ fs: ["a"] as K[] }); }
  return run();
}
// Direct.
function case2(): string {
  type K = "a" | "b";
  function f(fs: string[]): string { fs.push("z"); return fs.join(); }
  function run(): string { return f(["a"] as K[]); }
  return run();
}
// Conditional.
function case3(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function g(w: boolean): string { return f({ fs: w ? (["a"] as K[]) : [] }); }
  function run(): string { return g(true) + g(false); }
  return run();
}
// Conditional in.
function case4(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function g(w: boolean): string { return f({ fs: (w ? ["a"] : []) as K[] }); }
  function run(): string { return g(true) + g(false); }
  return run();
}
// Empty.
function case5(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f({ fs: [] as K[] }); }
  return run();
}
// Numbers.
function case6(): string {
  function f(p: { fs: (number | string)[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f({ fs: [1, 2] as number[] }); }
  return run();
}
// Angle.
function case7(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f({ fs: <K[]>["a"] }); }
  return run();
}
// Twice.
function case8(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f({ fs: ["a"] as K[] as K[] }); }
  return run();
}
// Satisfies.
function case9(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f({ fs: (["a"] satisfies K[]) as K[] }); }
  return run();
}
// Undefined way.
function case10(): string {
  type T = { v: "a" | "b" };
  function f(p?: { v: string }): string { if (p === undefined) { return "-"; } p.v += "z"; return p.v; }
  function g(w: boolean): string { return f(w ? ({ v: "a" } as T) : undefined); }
  function run(): string { return g(true) + g(false); }
  return run();
}
// Generic empty.
function case11(): string {
  function mk<T>(x: T): (T | null)[] { const r: (T | null)[] = [x] as T[]; r.push(null); return r; }
  function run(): string { return `${mk(1).length}`; }
  return run();
}
// Spread.
function case12(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f({ fs: [...(["a"] as K[]), "b"] }); }
  return run();
}
// Array of casts.
function case13(): string {
  type T = { v: "a" | "b" };
  function f(ts: { v: string }[]): string { for (const t of ts) { t.v += "z"; } return ts.map((t) => t.v).join(); }
  function run(): string { return f([{ v: "a" } as T, { v: "b" } as T]); }
  return run();
}
// Weak.
function case14(): string {
  type T = { w: string[]; v?: string };
  function f(p: Record<string, { v?: string }>): string { p.k = { v: "z" }; return Object.keys(p).join(); }
  function mk() { return { h: { w: ["a"] } as T }; }
  function run(): string { const o = { h: { w: ["a"] } as T }; return f(mk()) + f(o) + f(o); }
  return run();
}
// Object.
function case15(): string {
  type T = { v: "a" | "b" };
  function f(p: { v: string }): string { const t = p.v; p.v = "z"; return t + p.v; }
  function run(): string { return f({ v: "a" } as T); }
  return run();
}
// Optional missing.
function case16(): string {
  type T = { v: string }; type P = { v: string; w?: number };
  function f(p: P): string { p.w = (p.w ?? 0) + 1; return `${p.v}${p.w}`; }
  function run(): string { return f({ v: "a" } as T); }
  return run();
}
// Opt member.
function case17(): string {
  type T = { v?: "a" | "b" };
  function f(p: { v?: string }): string { const s = p.v ?? "-"; p.v = "z"; return s; }
  function run(): string { return f({} as T) + f({ v: "a" } as T); }
  return run();
}
// Record.
function case18(): string {
  function f(r: Record<string, number | string>): string { r["z"] = "s"; return Object.keys(r).join(); }
  function run(): string { return f({ a: 1 } as Record<string, number>) + f({} as Record<string, number>); }
  return run();
}
// Computed.
function case19(): string {
  function f(r: Record<string, number | null>): string { r["n"] = null; return Object.keys(r).join(); }
  function g(k: string): string { return f({ [k]: 1 } as Record<string, number>); }
  function run(): string { return g("q"); }
  return run();
}
// Tuple.
function case20(): string {
  function f(t: [string, number | null]): string { const s = `${t[0]}${t[1]}`; t[1] = null; return s; }
  function run(): string { return f(["a", 1] as [("a" | "b"), number]); }
  return run();
}
// Generic box.
function case21(): string {
  type Box<T> = { v: T; all: T[] };
  function f(b: Box<string>): string { b.v = "z"; b.all.push("y"); return b.v + b.all.join(); }
  function run(): string { return f({ v: "a", all: ["b"] } as Box<"a" | "b">); }
  return run();
}
// Union member.
function case22(): string {
  type U = { k: "a"; fs: ("x" | "y")[] } | { k: "b"; n: number };
  type V = { k: "a"; fs: string[] } | { k: "b"; n: number };
  function f(v: V): string { if (v.k === "a") { v.fs.push("z"); return v.fs.join(); } return `${v.n}`; }
  function run(): string { return f({ k: "a", fs: ["x"] } as U); }
  return run();
}
// Closure member.
function case23(): string {
  type T = { v: "a" | "b"; cb: (n: number) => number };
  function f(p: { v: string; cb: (n: number) => number }): string { p.v = "z"; return `${p.v}${p.cb(2)}`; }
  function run(): string { return f({ v: "a", cb: (n) => n * 2 } as T); }
  return run();
}
// Nested deep.
function case24(): string {
  type T = { a: { b: { c: ("x" | "y")[] }[] } };
  function f(t: { a: { b: { c: string[] }[] } }): string { t.a.b[0]?.c.push("z"); return JSON.stringify(t); }
  function run(): string { return f({ a: { b: [{ c: ["x"] }] } } as T); }
  return run();
}
// Returned.
function case25(): string {
  type K = "a" | "b";
  function mk() { return { fs: ["a"] as K[] }; }
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f(mk()) + f(mk()); }
  return run();
}
// Returned direct.
function case26(): string {
  type K = "a" | "b";
  const mk = () => ["a"] as K[];
  function f(g: () => string[]): string { const s = g(); s.push("z"); return s.join(); }
  function run(): string { return f(mk) + f(() => ["b"] as K[]); }
  return run();
}
// Async ret.
function case27(): string {
  type K = "a" | "b";
  const mk = (w: boolean) => (w ? { fs: ["a"] as K[] } : { fs: ["b"] as K[] });
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { return f(mk(true)) + f(mk(false)); }
  return run();
}
// Map to casts.
function case28(): string {
  type T = { v: "a" | "b" };
  function f(ts: { v: string }[]): string { for (const t of ts) { t.v += "z"; } return ts.map((t) => t.v).join(); }
  function run(): string { return f([1, 2].map((n) => ({ v: n === 1 ? "a" : "b" }) as T)); }
  return run();
}
// Named once.
function case29(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { const fs = ["a"] as K[]; return f({ fs }); }
  return run();
}
// Let once.
function case30(): string {
  type K = "a" | "b";
  function f(p: string[]): string { p.push("z"); return p.join(); }
  function run(): string { let fs = ["a"] as K[]; return f(fs); }
  return run();
}
// Member of cast.
function case31(): string {
  type T = { fs: ("a" | "b")[] };
  function f(p: string[]): string { p.push("z"); return p.join(); }
  function run(): string { return f(({ fs: ["a"] } as T).fs); }
  return run();
}
// Method of cast.
function case32(): string {
  type K = "a" | "b";
  function f(p: string[]): string { p.push("z"); return p.join(); }
  function run(): string { return f((["a", "b"] as K[]).filter((x) => x === "a")) + f((["b", "a"] as K[]).sort()); }
  return run();
}
// Call cast.
function case33(): string {
  type T = { v: "a" | "b" };
  function mk() { return { v: "a" as const }; }
  function f(t: { v: string }): string { t.v += "z"; return t.v; }
  function run(): string { return f(mk() as T); }
  return run();
}
// Const literal.
function case34(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { const o = { fs: ["a"] as K[] }; return f(o); }
  return run();
}
// Const literal twice.
function case35(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { const o = { fs: ["a"] as K[] }; return f(o) + f(o); }
  return run();
}
// Named twice.
function case36(): string {
  type K = "a" | "b";
  function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
  function run(): string { const fs = ["a"] as K[]; return f({ fs }) + f({ fs }); }
  return run();
}
// Object named twice.
function case37(): string {
  type T = { v: "a" | "b" };
  function f(p: { v: string }): string { const t = p.v; p.v = "z"; return t + p.v; }
  function run(): string { const o = { v: "a" } as T; return f(o) + f(o); }
  return run();
}
// Opt named.
function case38(): string {
  type T = { v?: "a" | "b" };
  function f(p: { v?: string }): string { const s = p.v ?? "-"; p.v = "z"; return s; }
  function run(): string { const o = {} as T; return f(o) + f(o); }
  return run();
}
// Nonnull read.
function case39(): string {
  type P = { x: number; t?: string }; function f(p: P): string { p.t = "k"; return p.t; }
  function run(): string { const o = { x: 1 }; return f(o) + f(o!) + o!.x; }
  return run();
}
// Nonnull write.
function case40(): string {
  type P = { v: string; w: number }; function f(p: P): string { const t = p.v; p.v = "k"; return t; }
  type K = "a" | "b" | "k";
  function run(): string { const o = { v: "a", w: 1 }; const r = f(o); o!.v = "b"; return r + f(o) + o!.w; }
  return run();
}
// Nonnull write optional.
function case41(): string {
  type P = { x: number; v: string | null }; function f(p: P): string { const t = p.v ?? "-"; p.v = null; return t; }
  function run(): string { const o = { x: 1, v: "a" }; const r = f(o); o!.v = "b"; return r + f(o) + o!.x; }
  return run();
}
// Pattern nonnull.
function case42(): string {
  type P = { x: number; t?: string }; function f(p: P): string { p.t = "k"; return p.t; }
  function run(): string { const o = { x: 1 }; const { x } = o!; return f(o) + f(o) + x; }
  return run();
}
function main(): string {
  check(1, case1(), "a,z");
  check(2, case2(), "a,z");
  check(3, case3(), "a,zz");
  check(4, case4(), "a,zz");
  check(5, case5(), "z");
  check(6, case6(), "1,2,z");
  check(7, case7(), "a,z");
  check(8, case8(), "a,z");
  check(9, case9(), "a,z");
  check(10, case10(), "az-");
  check(11, case11(), "2");
  check(12, case12(), "a,b,z");
  check(13, case13(), "az,bz");
  check(14, case14(), "h,kh,kh,k");
  check(15, case15(), "az");
  check(16, case16(), "a1");
  check(17, case17(), "-a");
  check(18, case18(), "a,zz");
  check(19, case19(), "q,n");
  check(20, case20(), "a1");
  check(21, case21(), "zb,y");
  check(22, case22(), "x,z");
  check(23, case23(), "z4");
  check(24, case24(), "{\"a\":{\"b\":[{\"c\":[\"x\",\"z\"]}]}}");
  check(25, case25(), "a,za,z");
  check(26, case26(), "a,zb,z");
  check(27, case27(), "a,zb,z");
  check(28, case28(), "az,bz");
  check(29, case29(), "a,z");
  check(30, case30(), "a,z");
  check(31, case31(), "a,z");
  check(32, case32(), "a,za,b,z");
  check(33, case33(), "az");
  check(34, case34(), "a,z");
  check(35, case35(), "a,za,z,z");
  check(36, case36(), "a,za,z,z");
  check(37, case37(), "azzz");
  check(38, case38(), "-z");
  check(39, case39(), "kk1");
  check(40, case40(), "ab1");
  check(41, case41(), "ab1");
  check(42, case42(), "kk1");
  return String(failed);
}
