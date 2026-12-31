// result: 0
// A parameter that its function only reads, given a value of a narrower type (PRF-367,
// D-1923), and a literal on each way out of a condition: the programs that
// tests/only_read_parameters.rs and tests/joint_types.rs of the product accept, with
// Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Box<T> { v: T; constructor(v: T) { this.v = v; } get(): T { return this.v; } }
// An index signature.
function case1(): string {
  function show(r: Record<string, unknown>): string { return Object.keys(r).join(","); }
  function run(p: { a: number; b: string }): string { return show(p) + p.a.toFixed(1); }
  return run({ a: 1, b: "x" });
}
// Its values, by each way to list them.
function case2(): string {
  function show(r: Record<string, string | number>): string { let s = ""; for (const k in r) { s += `${k}=${r[k]};`; } for (const [k, v] of Object.entries(r)) { s += `${k}:${v};`; } return s + Object.values(r).join("+"); }
  function run(p: { a: number; b: number }, q: Record<string, number>): string { return show(p) + show(q); }
  return run({ a: 1, b: 2 }, { c: 3 });
}
// An array.
function case3(): string {
  function sum(xs: (number | string)[]): number { let n = 0; for (const x of xs) { n += Number(x); } return n; }
  function run(xs: number[]): string { return `${sum(xs)}`; }
  return run([1, 2, 3]);
}
// A map and a set.
function case4(): string {
  function size(m: Map<string, string | number>, s: Set<string | null>): string { let t = ""; for (const [k, v] of m) { t += `${k}${v}`; } m.forEach((v) => { t += `${v}`; }); return `${m.size}${s.size}${m.get("a") ?? "-"}${s.has(null)}${t}`; }
  function run(m: Map<string, number>, s: Set<string>): string { return size(m, s); }
  return run(new Map([["a", 1], ["b", 2]]), new Set(["x"]));
}
// A read-only member and signature.
function case5(): string {
  function look(p: { v: string }, r: Record<string, number>): string { return `${p.v}${r["a"]}`; }
  function run(p: { readonly v: string }, r: { readonly [k: string]: number }): string { return look(p, r); }
  return run({ v: "q" }, { a: 4 });
}
// A class of the program.
function case6(): string {
  function look(b: Box<string | number>): string { return `${b.v}${b.get()}`; }
  function run(b: Box<number>): string { return look(b); }
  return run(new Box<number>(5));
}
// A constraint.
function case7(): string {
  function keys<T extends Record<string, unknown>>(r: T): string { return Object.keys(r).join(); }
  function run(p: { a: number }): string { return keys(p); }
  return run({ a: 1 });
}
// Closures of a const.
function case8(): string {
  const f = (xs: (number | string)[]): string => xs.join("-");
  const h = f;
  function run(xs: number[]): string { return f(xs) + h(xs) + ((ys: (number | string)[]) => ys.length)(xs); }
  return run([1, 2]);
}
// Kinds of parameters.
function case9(): string {
  function f({ v, at: { n } }: { v: string | number; at: { n: number | null } }): string { return `${v}${n}`; }
  function g(p: { v: string | null } = { v: null }): string { return p.v ?? "-"; }
  function h(...ps: { v: string | null }[]): string { return ps.map((p) => p.v ?? "-").join("+"); }
  function i(p?: { v: string | null }): string { return p?.v ?? "-"; }
  function run(s: { v: number; at: { n: number } }, t: { v: string }): string { return `${f(s)}${g(t)}${g()}${h(t, t)}${i(t)}${i()}`; }
  return run({ v: 1, at: { n: 2 } }, { v: "t" });
}
// A tree, two functions that call each other.
function case10(): string {
  type Tree = { v: string | null; kids: Tree[] }; type Full = { v: string; kids: Full[] };
  function count(t: Tree): number { let n = t.v === null ? 0 : 1; for (const kid of t.kids) { n += count(kid); } return n; }
  function even(t: Tree, d: number): boolean { return d === 0 || odd(t.kids[0] ?? t, d - 1); }
  function odd(t: Tree, d: number): boolean { return d !== 0 && even(t, d - 1); }
  function run(t: Full): string { return `${count(t)}${even(t, 3)}${even(t, 2)}`; }
  return run({ v: "a", kids: [{ v: "b", kids: [] }, { v: "c", kids: [{ v: "d", kids: [] }] }] });
}
// Methods of the value.
function case11(): string {
  interface Wide { v: string | number; name(): string; at(n: number): { v: string | number } }
  interface Narrow { v: number; name(): string; at(n: number): { v: number } }
  function f(p: Wide): string { return `${p.name()}${p.at(2).v}`; }
  function run(s: Narrow): string { return f(s); }
  return run({ v: 1, name: () => "n", at: (n) => ({ v: n + 1 }) });
}
// Tests and elements.
function case12(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { if (p.v === 1 && p.xs.length > 0 && p.at) { return typeof p.v === "string" ? "s" : `${p.xs[0]}`; } return "v" in p ? "in" : "out"; }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// Locals.
function case13(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { const q = p; let at = p.at; at = q.at; const xs = p.v === 1 ? q.xs : p.xs; return `${xs.length}${at.n}`; }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// A pattern.
function case14(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { const { xs: [a, ...rest], at: { n }, ...others } = p; return `${a}${n}${rest.length}${others.v}`; }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// Callbacks.
function case15(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { let n = 0; [p.at].forEach((at) => { n += at.n ?? 0; }); return p.xs.map((x) => `<${x}>`).join("") + p.xs.map(String).filter(Boolean).length + n + [p.at, p.at].filter((at) => at.n !== null).map((at) => at.n ?? 0).reduce((a, b) => a + b, 0) + (p.xs.some((x) => x === p.v) ? "y" : "n") + p.xs.indexOf(p.v); }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// Copies that are written.
function case16(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { const q = [...p.xs]; q.push("s"); q.reverse(); const r = p.xs.slice(); r[0] = "z"; const at = { ...p.at }; at.n = null; const seen = new Set(p.xs); seen.add("s"); return `${q.join()}|${r.join()}|${at.n}|${seen.size}`; }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// Copies that are sorted.
function case17(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { const ats = [p.at, { n: 3 }].sort((a, b) => (a.n ?? 0) - (b.n ?? 0)); return ats.map((at) => at.n).join() + p.xs.toSorted((a, b) => Number(a) - Number(b)).join(); }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// Texts of it.
function case18(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { return JSON.stringify(p.xs) + JSON.stringify(p.at) + Object.keys(p).length + Object.values(p.at).join() + Array.from(p.xs, (x) => `${x}!`).join(); }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// Its own list and functions.
function case19(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { const out: { n: number | null }[] = []; out.push(p.at); const n = () => p.xs.length; function m(xs: (string | number)[]): number { return xs.length; } const first = () => p.at; return `${out.length}${n()}${m(p.xs)}${first().n}${(() => p.xs)().length}`; }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// Its name given another value.
function case20(): string {
  type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
  type Narrow = { v: number; xs: number[]; at: { n: number } };
  function narrow(): Narrow { return { v: 1, xs: [3, 1, 2], at: { n: 7 } }; }
  function f(p: Wide): string { const n = p.xs.length; p = { v: "w", xs: ["k"], at: { n: null } }; return `${n}${p.v}${p.xs.length}`; }
  function run(s: Narrow): string { const t = f(s); return `${t}/${s.v.toFixed(1)}/${s.xs.map((x) => x.toFixed(0)).join()}/${s.at.n.toFixed(0)}`; }
  return run(narrow());
}
// A literal that calls read and write.
function case21(): string {
  type P = { limit: number; token?: string };
  function show(r: Record<string, unknown>): string { return Object.keys(r).join(","); }
  function g(p: P): string { p.token = "a"; return p.token; }
  function run(): string { const o = { limit: 5 }; return show(o) + g(o) + show(o) + o.limit.toFixed(1); }
  return run();
}
// A literal on each branch.
function case22(): string {
  type P = { limit: number; token?: string; sort?: string | null };
  function f(p: P): string { const t = `${p.limit}${p.token ?? "-"}${p.sort ?? "-"}`; p.token = "x"; p.sort = null; return t; }
  function run(more: boolean, t: string): string { const o = more ? { limit: 5, token: t } : { limit: 6 }; let s = f(o); for (let i = 0; i < 2; i++) { s += f(o); } return s + o.limit; }
  return run(true, "t") + run(false, "t");
}
// One given to one call, and one of three branches.
function case23(): string {
  type P = { limit: number; token?: string; sort?: string | null };
  function f(p: P): string { const t = `${p.limit}${p.token ?? "-"}${p.sort ?? "-"}`; p.token = "x"; p.sort = null; return t; }
  function run(more: boolean, t: string): string { const o = more ? { limit: 5, token: t } : t === "" ? { limit: 7 } : { limit: 6, sort: "a" }; const g = () => f(o); return g() + g(); }
  function once(more: boolean): string { const o = more ? { limit: 5, token: "t" } : { limit: 5 }; return f(o); }
  return run(true, "t") + run(false, "") + run(false, "t") + once(true) + once(false);
}
function main(): string {
  check(1, case1(), "a,b1.0");
  check(2, case2(), "a=1;b=2;a:1;b:2;1+2c=3;c:3;3");
  check(3, case3(), "6");
  check(4, case4(), "211falsea1b212");
  check(5, case5(), "q4");
  check(6, case6(), "55");
  check(7, case7(), "a");
  check(8, case8(), "1-21-22");
  check(9, case9(), "12t-t+tt-");
  check(10, case10(), "4falsetrue");
  check(11, case11(), "n3");
  check(12, case12(), "3/1.0/3,1,2/7");
  check(13, case13(), "37/1.0/3,1,2/7");
  check(14, case14(), "3721/1.0/3,1,2/7");
  check(15, case15(), "<3><1><2>3714y1/1.0/3,1,2/7");
  check(16, case16(), "s,2,1,3|z,1,2|null|4/1.0/3,1,2/7");
  check(17, case17(), "3,71,2,3/1.0/3,1,2/7");
  check(18, case18(), "[3,1,2]{\"n\":7}373!,1!,2!/1.0/3,1,2/7");
  check(19, case19(), "13373/1.0/3,1,2/7");
  check(20, case20(), "3w1/1.0/3,1,2/7");
  check(21, case21(), "limitalimit,token5.0");
  check(22, case22(), "5t-5x-5x-56--6x-6x-6");
  check(23, case23(), "5t-5x-7--7x-6-a6x-5t-5--");
  return String(failed);
}
