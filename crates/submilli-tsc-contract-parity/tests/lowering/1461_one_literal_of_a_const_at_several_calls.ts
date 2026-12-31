// result: 0
// One literal held by a `const` and given to several calls (PRF-365, D-1871):
// what each call writes is what the next one reads. Each program is one that
// tests/joint_types.rs of the product accepts, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
// Twice.
function case1(): string {
  type P = { limit: number; sort: string; token?: string };
  function f(p: P): string { const t = p.token ?? "-"; p.token = `${t}x`; return t; }
  function run(): string { const o = { limit: 5, sort: "t" }; return f(o) + f(o) + f(o); }
  return run();
}
// Optional member written.
function case2(): string {
  type P = { limit: number; sort?: string };
  function f(p: P): string { const t = p.sort ?? "-"; p.sort = undefined; return t; }
  function run(): string { const o = { limit: 5, sort: "t" }; return f(o) + f(o); }
  return run();
}
// Nullable member.
function case3(): string {
  type V = { v: string | null };
  function f(p: V): string { const t = p.v ?? "-"; p.v = null; return t; }
  function run(): string { const o = { v: "a" }; return f(o) + f(o); }
  return run();
}
// Typed array in a literal.
function case4(): string {
  type Q = { fields: string[]; n?: number };
  function f(q: Q): number { q.fields.push("zz"); return q.fields.length; }
  function run(): string { const fs: ("a" | "b")[] = ["a"]; return `${f({ fields: fs })}${f({ fields: fs })}`; }
  return run();
}
// Typed array shorthand.
function case5(): string {
  type Q = { fields: string[]; n?: number };
  function f(q: Q): number { q.fields.push("zz"); return q.fields.length; }
  function run(): string { const fields: ("a" | "b")[] = ["a"]; return `${f({ fields })}${f({ fields, n: 2 })}`; }
  return run();
}
// Typed array length.
function case6(): string {
  function f(q: string[]): number { q.push("zz"); return q.length; }
  function run(): string { const fs: ("a" | "b")[] = ["a"]; f(fs); f(fs); return `${fs.length}${fs.join("+")}`; }
  return run();
}
// Loop.
function case7(): string {
  type P = { limit: number; token?: string };
  function f(p: P): string { p.token = `${p.token ?? ""}x`; return p.token; }
  function run(): string { const o = { limit: 5 }; let s = ""; for (let i = 0; i < 3; i++) { s += f(o); } return s; }
  return run();
}
// Closure.
function case8(): string {
  type P = { limit: number; token?: string };
  function f(p: P): string { p.token = `${p.token ?? ""}x`; return p.token; }
  function run(): string { const o = { limit: 5 }; const g = () => f(o); return g() + g() + f(o); }
  return run();
}
// Try.
function case9(): string {
  type P = { limit: number; token?: string };
  function f(p: P): string { p.token = `${p.token ?? ""}x`; if (p.token === "xx") throw new Error("no"); return p.token; }
  function run(): string { const o = { limit: 5 }; let s = f(o); try { s += f(o); } catch { s += "!"; } return s + f(o); }
  return run();
}
// Options by default.
function case10(): string {
  type P = { limit: number; token?: string };
  function f(p?: P): string { return p?.token ?? "-"; }
  function run(): string { const o = { limit: 5 }; return f(o) + f(o) + f(); }
  return run();
}
// Union parameter.
function case11(): string {
  type P = { k: number; t?: string } | { z: string }; function f(p: P): string { return "k" in p ? (p.t ?? "-") : p.z; }
  function run(): string { const o = { k: 1 }; return f(o) + f(o); }
  return run();
}
// Class agrees.
type Shown = { k: number; t?: string }; class S { constructor(readonly p: Shown) {} set(): string { this.p.t = "s"; return this.p.t; } }
function case12(): string { const o = { k: 1 }; return new S(o).set() + new S(o).set() + o.k; }
// Other member read.
function case13(): string {
  type V = { v: string | null; n: number };
  function f(p: V): void { p.v = null; p.n += 1; }
  function run(): string { const o = { v: "a", n: 1 }; f(o); f(o); return `${o.n}`; }
  return run();
}
// Member written, never read.
function case14(): string {
  type V = { v: string | null }; function f(p: V): string { const t = p.v ?? "-"; p.v = null; return t; }
  function run(): string { const o = { v: "a" }; const s = f(o); o.v = "b"; return s + f(o) + f(o); }
  return run();
}
// Value tested.
function case15(): string {
  type P = { x: number; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}x`; return p.t; }
  function run(): string { const o = { x: 5 }; return f(o) + f(o) + ("t" in o) + (o === o); }
  return run();
}
// Tuple that no read disagrees on.
function case16(): string {
  function f(p: [number | string, string]): string { p[0] = "z"; return p.join(); }
  function run(): string { const t: [number, string] = [1, "a"]; return f(t) + f(t) + t[1].length; }
  return run();
}
// Array push own after wider.
function case17(): string {
  type K = "a" | "b";
  function add(p: { xs: string[] }): string { p.xs.push("zz"); return p.xs.join(); }
  function run(): string { const fs: K[] = ["a"]; const a = add({ xs: fs }); fs.push("b"); return a + add({ xs: fs }); }
  return run();
}
// Array indexOf join after wider.
function case18(): string {
  type K = "a" | "b";
  function add(p: { xs: string[] }): string { p.xs.push("zz"); return p.xs.join(); }
  function run(): string { const fs: K[] = ["a"]; const a = add({ xs: fs }); return a + fs.join() + fs.indexOf("a") + fs.includes("b"); }
  return run();
}
// Writes through a typed const.
function case19(): string {
  type S = { limit: number; q?: string }; type P = { limit: number; q?: string; token?: string };
  function f(p: P): string { return `${p.limit}${p.q ?? "-"}${p.token ?? "-"}`; }
  function run(): string { const o: S = { limit: 5 }; o.q = "k"; const s = f(o); o.limit = 7; return s + f(o); }
  return run();
}
// Alias at the added member's type.
function case20(): string {
  type P = { x: number; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}x`; return p.t; }
  function run(): string { const o = { x: 5 }; const p: P = o; return f(o) + f(p) + f(o); }
  return run();
}
// A typed const holds it.
function case21(): string {
  type P = { limit: number; token?: string };
  function f(p: P): string { return p.token ?? "-"; }
  function run(): string { const o = { limit: 5 }; const p: P = o; p.token = "k"; return f(o) + f(p); }
  return run();
}
// Pushed twice.
function case22(): string {
  type P = { limit: number; token?: string };
  function run(): string { const xs: P[] = []; const o = { limit: 5 }; xs.push(o); xs.push(o); xs[0].token = "a"; return JSON.stringify(xs); }
  return run();
}
// Shadowed by another variable.
function case23(): string {
  type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
  function f(p: P): string { return p.token ?? "-"; } function g(q: Q): string { return "" + (q.token ?? 1); }
  function run(): string { const o = { limit: 5 }; let s = f(o); { const o = { limit: 6 }; s += g(o) + g(o); } return s + f(o); }
  return run();
}
// Write between, agreeing.
function case24(): string {
  type P = { limit: number; token?: string };
  function f(p: P): string { p.token = `${p.token ?? ""}x`; return p.token + p.limit; }
  function run(): string { const o = { limit: 5 }; let s = f(o); o.limit = 6; return s + f(o); }
  return run();
}
// Keys read.
function case25(): string {
  type P = { limit: number; token?: string }; function f(p: P): void { p.token = "a"; }
  function run(): string { const o = { limit: 5 }; f(o); f(o); return Object.keys(o).join() + ("token" in o); }
  return run();
}
// Array spread copy.
function case26(): string {
  type K = "a" | "b"; function f(xs: string[]): string { xs.push("z"); return xs.join("+"); }
  function run(): string { const o: K[] = ["a"]; return f(o) + f([...o]) + f([...o, "q"]) + f(o); }
  return run();
}
// Array spread shares its elements, agreeing.
function case27(): string {
  type P = { k: number; t?: string }; function f(ps: P[]): string { const t = ps[0].t ?? "-"; ps[0].t = "s"; return t; }
  function run(): string { const o = [{ k: 1 }]; return f([...o]) + f(o) + f([...o]); }
  return run();
}
// Spread copy that agrees.
function case28(): string {
  type P = { limit: number; token?: string };
  function f(p: P): string { p.token = `${p.token ?? ""}x`; return p.token; }
  function run(): string { const o = { limit: 5 }; return f(o) + f({ ...o }) + f({ ...o, limit: 2 }) + f(o); }
  return run();
}
// Spread copy, overwritten.
function case29(): string {
  type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
  function f(p: P): void { p.token = "a"; } function g(q: Q): string { return (q.token ?? 1).toFixed(1); }
  function run(): string { const o = { limit: 5 }; f(o); return g({ ...o, token: 2 }); }
  return run();
}
// Spread and a call.
function case30(): string {
  type P = { limit: number; cursor?: string; t?: number }; function f(p: P): string { return p.limit + (p.cursor ?? "-"); }
  function run(): string { const o = { limit: 5 }; let c = ""; let s = ""; for (let i = 0; i < 2; i++) { s += c.length === 0 ? f(o) : f({ ...o, cursor: c }); c = "x"; } return s; }
  return run();
}
// Taken apart.
function case31(): string {
  type P = { x: number; y: string; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}x`; return p.t; }
  function run(): string { const o = { x: 5, y: "k" }; const { x, y: z } = o; const s = f(o); const { "x": w } = o; return s + f(o) + x + z + w; }
  return run();
}
// Discriminated own type.
function case32(): string {
  type A = { k: "a"; x: number } | { k: "b"; y: string }; function f(r: { k: "a" | "b"; x?: number; y?: string }): void { r.k = "b"; r.y = "s"; }
  function run(): string { const c = [1].length > 0; const o: A = c ? { k: "a", x: 1 } : { k: "b", y: "q" }; f(o); f(o); return o.k; }
  return run();
}
// A const in a const's literal.
function case33(): string {
  type Q = { fields: string[]; limit?: number };
  function f(q: Q): string { q.fields.push("z"); return q.fields.join("+"); }
  function run(): string { const fields: ("a" | "b")[] = ["a"]; const o = { fields }; return f(o) + f(o); }
  return run();
}
// A const in two consts' literals.
function case34(): string {
  type Q = { i: { x: number; t?: string } }; type R = { j: { x: number; t?: string }; n: number };
  function f(q: Q): void { q.i.t = "s"; } function g(q: R): string { return q.j.t ?? "-"; }
  function run(): string { const i = { x: 1 }; const a = { i }; const b = { j: i, n: 1 }; f(a); f(a); return g(b) + g(b); }
  return run();
}
// A member spread twice.
function case35(): string {
  type Q = { fields: string[]; events: string[] };
  function f(q: Q): string { q.fields.push("z"); return q.fields.join("+"); }
  function run(): string { const fields: ("a" | "b")[] = ["a"]; const base = { fields, limit: 5 }; return f({ ...base, events: ["x"] }) + f({ ...base, events: [] }); }
  return run();
}
// Array of a const's.
function case36(): string {
  type P = { limit: number; token?: string };
  function f(ps: P[]): string { for (const p of ps) p.token = "k"; return `${ps.length}`; }
  function run(): string { const o = { limit: 5 }; const xs = [o, o]; return f(xs) + f(xs) + JSON.stringify(o); }
  return run();
}
// Arr of const elements by index.
function case37(): string {
  type P = { k: number; t?: string }; function f(ps: P[]): string { ps[0].t = "s"; ps.push({ k: 2, t: "q" }); return ps.map(p => p.t ?? "-").join(); }
  function run(): string { const a = { k: 1 }; const xs = [a]; return f(xs) + f(xs) + a.k; }
  return run();
}
// Nested array of literal members.
function case38(): string {
  type P = { rows: { id: number; tag?: string }[] }; function f(p: P): string { p.rows[0].tag = "a"; p.rows.push({ id: 2, tag: "q" }); return p.rows.map(r => r.tag ?? "-").join(); }
  function run(): string { const o = { rows: [{ id: 1 }] }; return f(o) + f(o); }
  return run();
}
// Readonly member nested, kept.
function case39(): string {
  type S = { m: { readonly a: number } }; function f(p: { m: { readonly a: number }; z?: string }): number { return p.m.a; }
  function run(): string { const o: S = { m: { a: 1 } }; return "" + f(o) + f(o); }
  return run();
}
// Readonly array nested.
function case40(): string {
  type S = { m: { readonly xs: readonly number[]; k: number } }; function f(p: { m: { readonly xs: readonly number[]; k: number; j?: number }; z?: string }): number { return p.m.k; }
  function run(): string { const o: S = { m: { xs: [1], k: 2 } }; return "" + f(o) + f(o); }
  return run();
}
// Regexp member.
function case41(): string {
  function f(p: { r: RegExp; z?: string }): string { return "" + p.r.test("a"); }
  function run(): string { const o = { r: /a/ }; return f(o) + f(o); }
  return run();
}
// Record given to two.
function case42(): string {
  function f(r: Record<string, number | string>): string { r.z = "s"; return Object.keys(r).join(); }
  function run(): string { const r: Record<string, number> = { a: 1 }; return f(r) + f(r); }
  return run();
}
// Empty object at a record.
function case43(): string {
  function keys(r: Record<string, unknown>): string { return Object.keys(r).join(); }
  function run(): string { const env = {}; return "k" + keys(env) + keys(env); }
  return run();
}
function main(): string {
  check(1, case1(), "--x-xx");
  check(2, case2(), "t-");
  check(3, case3(), "a-");
  check(4, case4(), "23");
  check(5, case5(), "23");
  check(6, case6(), "3a+zz+zz");
  check(7, case7(), "xxxxxx");
  check(8, case8(), "xxxxxx");
  check(9, case9(), "x!xxx");
  check(10, case10(), "---");
  check(11, case11(), "--");
  check(12, case12(), "ss1");
  check(13, case13(), "3");
  check(14, case14(), "ab-");
  check(15, case15(), "xxxtruetrue");
  check(16, case16(), "z,az,a1");
  check(17, case17(), "a,zza,zz,b,zz");
  check(18, case18(), "a,zza,zz0false");
  check(19, case19(), "5k-7k-");
  check(20, case20(), "xxxxxx");
  check(21, case21(), "kk");
  check(22, case22(), "[{\"limit\":5,\"token\":\"a\"},{\"limit\":5,\"token\":\"a\"}]");
  check(23, case23(), "-11-");
  check(24, case24(), "x5xx6");
  check(25, case25(), "limit,tokentrue");
  check(26, case26(), "a+za+z+za+z+q+za+z+z");
  check(27, case27(), "-ss");
  check(28, case28(), "xxxxxxx");
  check(29, case29(), "2.0");
  check(30, case30(), "5-5x");
  check(31, case31(), "xxx5k5");
  check(32, case32(), "b");
  check(33, case33(), "a+za+z+z");
  check(34, case34(), "ss");
  check(35, case35(), "a+za+z+z");
  check(36, case36(), "22{\"limit\":5,\"token\":\"k\"}");
  check(37, case37(), "s,qs,q,q1");
  check(38, case38(), "a,qa,q,q");
  check(39, case39(), "11");
  check(40, case40(), "22");
  check(41, case41(), "truetrue");
  check(42, case42(), "a,za,z");
  check(43, case43(), "k");
  return String(failed);
}
