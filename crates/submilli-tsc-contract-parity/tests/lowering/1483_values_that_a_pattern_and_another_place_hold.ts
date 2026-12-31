// result: 0
// A value that a pattern and another place hold at types that one serves (PRF-384, D-1945
// to D-1948): what is written through the one is what is read through the other. Each
// program is one that tests/given_on.rs of the product accepts, with Node's result.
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
function upper(xs: string[]): string {
  return xs.map((x) => x.toUpperCase()).join();
}
function case1(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let r: string[] = []; let s: SN[] = []; ([...r] = (s = ["a"])); s.push(1); return upper(r);
  }
  return run(true);
}
function case2(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let r: { y: string[] } = { y: [] }; let s: { y: string[] } = { y: [] }; ({ ...r } = (s = { y: ["a"] })); s.y.push("z"); return upper(r.y);
  }
  return run(true);
}
function case3(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = () => ["a"]; for ({ p: a } of [{ p: ["a"] }, { p: mk() }]) a.push(1); return a.join();
  }
  return run(true);
}
function case4(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = () => ({ p: ["a"] }); for ({ p: a } of [{ p: ["a"] }, mk()]) a.push(1); return a.join();
  }
  return run(true);
}
function case5(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const k = ["a"]; for ({ p: a } of [{ p: ["b"] }, { p: k }]) a.push(1); return a.join();
  }
  return run(true);
}
function case6(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const k = ["a"]; let q: readonly SN[] = []; for ({ p: q } of [{ p: ["a"] }, { p: k }]) { } return upper(k) + q.join();
  }
  return run(true);
}
function case7(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: SN[] = []; const c = (o = []); const p: SN[] = c; o.push(1); return p.join();
  }
  return run(true);
}
function case8(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: SN[] = []; const c = (o = []); const p: readonly SN[] = c; o.push(1); return p.join();
  }
  return run(true);
}
function case9(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: SN[] = []; const c = (o = []); o.push(1); return `${c.length}`;
  }
  return run(true);
}
function case10(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const f = (q: SN[]) => q.join(); let o: SN[] = []; const c = (o = []); o.push(1); return f(c);
  }
  return run(true);
}
function case11(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: SN[] = []; const c = (o = []); const p: { x: SN[] } = { x: c }; o.push(1); return p.x.join();
  }
  return run(true);
}
function case12(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: SN[] = []; const f = () => (o = []); const p: SN[] = f(); o.push(1); return p.join();
  }
  return run(true);
}
function case13(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = { x: [] }; const p: string[] = c.x; const q: string[] = c.x; q.push("a"); return upper(p);
  }
  return run(true);
}
function case14(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d: { readonly x: readonly SN[]; n: number } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return d.x.join() + n;
  }
  return run(true);
}
function case15(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; m: string[]; n: number } = { x: [], m: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], m: ["b"], n: 1 })).m; s.x.push(1); return upper(d);
  }
  return run(true);
}
function case16(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const run = (f: () => void) => { f(); }; run(() => ({ n } = (s = { x: ["a"], n: 1 }))); s.x.push(1); return s.x.join();
  }
  return run(true);
}
function case17(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return s.x.join() + n;
  }
  return run(true);
}
function case18(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: string[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push("z"); return upper(d.x) + n;
  }
  return run(true);
}
function case19(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const { n: m } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return `${m}`;
  }
  return run(true);
}
function case20(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { v: number; t?: string } = { v: 0 }; let v = 0; const d = ({ v } = (s = { v: 1 })); s.t = "a"; return `${d.v}`;
  }
  return run(true);
}
function case21(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: [], n: 1 })); const p: SN[] = d.x; s.x.push(1); return p.join() + d.n + n;
  }
  return run(true);
}
function case22(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: SN[] = []; o = []; const p: string[] = []; o.push(1); return upper(p);
  }
  return run(true);
}
function case23(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: string[] = []; let q: string[] = []; const c = (q = o = []); const p: string[] = c; o.push("a"); return upper(p) + upper(q);
  }
  return run(true);
}
function case24(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: string[] | null = null; const c = (o = []); const p: string[] | undefined = c; return upper(p ?? []);
  }
  return run(true);
}
function case25(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: SN[] = []; const c = (o = []); const p: Iterable<SN> = c; o.push(1); return [...p].join();
  }
  return run(true);
}
function case26(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: SN[] = []; const c = (o = []); const p: unknown = c; o.push(1); return typeof p;
  }
  return run(true);
}
function case27(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number; y: number } = { x: [], n: 0, y: 0 }; let n = 0; let c = 0; ([{ y: c }] = [({ n } = (s = { x: ["a"], n: 1, y: 2 }))]); s.x.push(1); return s.x.join() + c + n;
  }
  return run(true);
}
function case28(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let q: { readonly x: readonly SN[]; n: number } = { x: [], n: 0 }; let n = 0; q = { n } = s = { x: ["a"], n: 1 }; s.x.push(1); return q.x.join();
  }
  return run(true);
}
function case29(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const f = (q: { readonly x: readonly SN[]; n: number }) => { s.x.push(1); return q.x.join(); }; return f({ n } = (s = { x: ["a"], n: 1 }));
  }
  return run(true);
}
function case30(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d: unknown = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return typeof d;
  }
  return run(true);
}
function case31(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; w && ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return s.x.join();
  }
  return run(true);
}
function case32(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const { x }: { readonly x: readonly SN[]; n: number } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return x.join();
  }
  return run(true);
}
function case33(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const f = (): { readonly x: readonly SN[]; n: number } => ({ n } = (s = { x: ["a"], n: 1 })); const d = f(); s.x.push(1); return d.x.join();
  }
  return run(true);
}
function case34(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: { readonly v: string } = { v: "" }; const d = [(p = { v: "a" })]; d[0].v = "b"; return p.v;
  }
  return run(true);
}
function case35(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: SN[] = []; let q: SN[] = []; p = q = ["a"]; q.push(1); return p.join();
  }
  return run(true);
}
function case36(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: SN[] = []; let q: SN[] = []; const d: SN[] = (p = q = ["a"]); q.push(1); return d.join();
  }
  return run(true);
}
function case37(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: SN[] = []; let q: SN[] = []; const f = (): void => { p = q = ["a"]; }; f(); q.push(1); return p.join();
  }
  return run(true);
}
function case38(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: SN[] = []; let q: SN[] = []; const run = (f: () => void): void => { f(); }; run(() => (p = q = ["a"])); q.push(1); return p.join();
  }
  return run(true);
}
function case39(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: SN[] | null = null; let q: SN[] | null = null; const d = (p ??= q ??= ["a"]); q!.push(1); return d.join();
  }
  return run(true);
}
function case40(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: readonly SN[] = []; let q: SN[] = []; const n = (p = q = ["a"]).length; q.push(1); return p.join() + n;
  }
  return run(true);
}
function case41(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const f = (p: SN[] | null, q: SN[] | null) => { const d = (p ??= q ??= ["a"]); q?.push(1); return d.join(); }; return f(null, null);
  }
  return run(true);
}
function case42(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: readonly string[] = []; const c = (p = []); const q: string[] = c; q.push("a"); return p.map((x) => x.toUpperCase()).join();
  }
  return run(true);
}
function case43(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let xs: string[] = []; const reset = () => (xs = []); reset(); const y: readonly string[] = reset(); xs.push("a"); return y.join();
  }
  return run(true);
}
function case44(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; const l = [{ p1: { v: "a" } }]; for ({ p1: a2 = (s3 = { v: "a" }) } of l) { } a2.v = 7; return "";
  }
  return run(true);
}
function case45(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; for ({ p1: a2 = (s3 = { v: "a" }) } of [{ p1: { v: "a" } }]) { } a2.v = 7; return "";
  }
  return run(true);
}
function case46(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; const l = [w ? { p1: { v: "a" } } : { p1: { v: "a" } }]; for ({ p1: a2 = (s3 = { v: "a" }) } of l) { } a2.v = 7; return "";
  }
  return run(true);
}
function case47(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let a2: { v: SN } = { v: "a" }; const l = [w ? { p1: { v: "a" } } : { p1: { v: "a" } }]; for ({ p1: a2 } of l) { } a2.v = 7; return "";
  }
  return run(true);
}
function case48(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; const l = [{ p1: { v: "a" }, z: (["a"] satisfies SN[]) }]; for ({ p1: a2 = (s3 = { v: "a" }) } of l) { } a2.v = 7; return "";
  }
  return run(true);
}
function case49(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; const l = { p1: { v: "a" } }; ({ p1: a2 = (s3 = { v: "a" }) } = l); a2.v = 7; return "";
  }
  return run(true);
}
function case50(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let r: { readonly z: SN[]; n: number } = { z: [], n: 0 }; let s: { readonly z: SN[]; n: number } = { z: [], n: 0 }; let n = 0; ({ ...r } = { n } = (s = { z: ["a"], n: 1 })); r.z.push(1); return s.z.join() + n;
  }
  return run(true);
}
function case51(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let r: readonly SN[][] = []; let l = 0; ([...r] = { length: l } = [["a"], ["b"]]); r[1]!.push(1); return r.join() + l;
  }
  return run(true);
}
function case52(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let r: { readonly z: SN[]; n: number } = { z: [], n: 0 }; let u: unknown = null; ({ ...r } = (u = { z: ["a"], n: 1 })); r.z.push(1); return r.z.join() + typeof u;
  }
  return run(true);
}
function case53(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = () => ({ y: ["a"], n: 1 }); let n = 0; let o: { y: string[]; n: number } = { y: [], n: 0 }; ({ y: b } = o = { n } = mk()); o.y.push("z"); return upper(b) + n;
  }
  return run(true);
}
function case54(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = (): SN[] => ["a"]; const c = ({ z: a } = w ? { z: mk() } : { z: ["a"] }); a.push(1); return c.z.join();
  }
  return run(true);
}
function case55(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const k: SN[] = ["a"]; const c = ({ z: a } = w ? { z: ["a"] } : { z: k }); a.push(1); return c.z.join();
  }
  return run(true);
}
function case56(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = (): SN[] => ["a"]; let q: { z: SN[] } = { z: [] }; q = { z: a } = w ? { z: ["a"] } : { z: mk() }; a.push(1); return q.z.join();
  }
  return run(true);
}
function case57(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = (): SN[] => ["a"]; const { z } = ({ z: a } = w ? { z: ["a"] } : { z: mk() }); a.push(1); return z.join();
  }
  return run(true);
}
function case58(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = (): SN[] => ["a"]; const c = ([a] = w ? [mk(), 1] : [["a"], 1]); a.push(1); return c.join();
  }
  return run(true);
}
function case59(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: [SN[], number] = [[], 0]; const k: SN[] = ["z"]; const c: [SN[], number] = ([a] = w ? [["a"], 1] : (s = [k, 1])); a.push(1); return c.join() + s.join();
  }
  return run(true);
}
function case60(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: string[] = []; ([b] = [w ? ["a"] : (p = []), 1]); b.push("z"); return upper(b) + upper(p);
  }
  return run(true);
}
function case61(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: readonly string[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], n: 1 })).x; return upper(d) + s.x.join() + n;
  }
  return run(true);
}
function case62(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { x: readonly string[] } = { x: [] }; let t: { x: readonly string[] } = { x: [] }; const { x } = s = t = { x: ["a"] }; return upper(x) + s.x.join() + t.x.join();
  }
  return run(true);
}
function case63(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { z: readonly string[]; n: number } = { z: [], n: 0 }; let n = 0; const { z } = ({ n } = (s = { z: ["a"], n: 1 })); return upper(z) + s.z.join() + n;
  }
  return run(true);
}
function case64(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { z: readonly SN[]; n: number } = { z: [], n: 0 }; let n = 0; const { ...z } = ({ n } = (s = { z: ["a"], n: 1 })); s.z = [1]; z.z.push("b"); return upper(z.z) + n;
  }
  return run(true);
}
function case65(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { z: readonly string[]; n: number } = { z: [], n: 0 }; let n = 0; const z = { ...({ n } = (s = { z: ["a"], n: 1 })) }; return upper(z.z) + s.z.join() + n;
  }
  return run(true);
}
function case66(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: [readonly string[], number] = [[], 0]; let n = 0; const [c] = ([, n] = (s = [["a"], 1])); return upper(c) + s.join() + n;
  }
  return run(true);
}
function case67(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { z: { readonly x: SN }; n: number } = { z: { x: 0 }, n: 0 }; let n = 0; const d = ({ n } = (s = { z: { x: "a" }, n: 1 })).z; d.x = "b"; return `${s.z.x}${n}`;
  }
  return run(true);
}
function case68(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const f = (p: { a: SN[]; n: number } | null) => { let n = 0; const d = ({ n } = (p ??= { a: ["a"], n: 1 })); d.a.push(1); return p.a.join() + n; }; return f(null);
  }
  return run(true);
}
function case69(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const m: Record<string, SN[]> = {}; const last = (a = m["x"] ??= ["q"]); last.push(1); return a.join();
  }
  return run(true);
}
function case70(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const m: Record<string, SN[]> = {}; const f = () => (a = m["x"] ||= ["q"]); f().push(1); return a.join();
  }
  return run(true);
}
function case71(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const f = (p: SN[] | null) => { const d = (a = p ??= ["a"]); d.push(1); return a.join(); }; return f(null);
  }
  return run(true);
}
function case72(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = (): SN[] => ["q"]; let p: SN[] = []; const c = w ? (p = (a = ["a"])) : mk(); c.push(1); return p.join();
  }
  return run(true);
}
function case73(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: SN[] = []; let q: SN[] = []; const d = [...(p = q = ["a"])]; q.push(1); return upper(d) + p.join();
  }
  return run(true);
}
function case74(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: { v: SN } = { v: 0 }; let q: { v: SN } = { v: 0 }; const d = { ...(p = q = { v: "a" }) }; q.v = 1; return upper([d.v]) + String(p.v);
  }
  return run(true);
}
function case75(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: SN[] = []; let q: SN[] = []; const d = (p = q = ["a"]).map((x) => x.toUpperCase()); q.push(1); return upper(d) + p.join();
  }
  return run(true);
}
function case76(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: SN[] = []; let q: SN[] = []; let t = ""; (p = q = ["a"]).forEach((x) => { t += x.toUpperCase(); }); q.push(1); return t + p.join();
  }
  return run(true);
}
function case77(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: { v: SN } = { v: 0 }; let q: { v: SN } = { v: 0 }; const c: [{ v: SN }, number] = [...([q] = [(p ??= { v: "a" }), 1])]; c[0].v = 1; return String(p.v);
  }
  return run(true);
}
function case78(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: string[] = []; const k = (p = []); return String(new Set(k).size) + p.length;
  }
  return run(true);
}
function case79(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const id = <X>(x: X): X => x; let p: string[] = []; const c: string[] = id(p = []); p.push("a"); return upper(c);
  }
  return run(true);
}
function case80(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const id = <X>(x: X): X => x; let p: string[] = []; const k = { a: (p = []), b: 1 }; return String(id(k).b) + p.length;
  }
  return run(true);
}
function case81(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const f = <X>(x: X[]): number => x.length; const g = <X>(x: readonly X[]): number => x.length; const h = <X>(...x: X[]): number => x.length; let p: K[] = []; const k = (p = []); return `${f(k)}${g(k)}${h(k)}${p.length}`;
  }
  return run(true);
}
function case82(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: string[] = []; const k = { a: (p = []), b: 1 }; const o = Object.assign({ c: 1 }, k); return `${o.c}${o.b}${[k].includes(k)}${p.length}`;
  }
  return run(true);
}
function case83(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: readonly SN[][] = []; const c = (p = []); const q: readonly string[][] = c; return `${q.length}${p.length}`;
  }
  return run(true);
}
function case84(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let p: { readonly x: readonly SN[] } = { x: [] }; p = { x: (a = []) }; a.push(1); return p.x.join();
  }
  return run(true);
}
function main(): string {
  check(1, case1(), "A");
  check(2, case2(), "A,Z");
  check(3, case3(), "a,1");
  check(4, case4(), "a,1");
  check(5, case5(), "a,1");
  check(6, case6(), "Aa");
  check(7, case7(), "1");
  check(8, case8(), "1");
  check(9, case9(), "1");
  check(10, case10(), "1");
  check(11, case11(), "1");
  check(12, case12(), "1");
  check(13, case13(), "A");
  check(14, case14(), "a,11");
  check(15, case15(), "B");
  check(16, case16(), "a,1");
  check(17, case17(), "a,11");
  check(18, case18(), "A,Z1");
  check(19, case19(), "1");
  check(20, case20(), "1");
  check(21, case21(), "111");
  check(22, case22(), "");
  check(23, case23(), "AA");
  check(24, case24(), "");
  check(25, case25(), "1");
  check(26, case26(), "object");
  check(27, case27(), "a,121");
  check(28, case28(), "a,1");
  check(29, case29(), "a,1");
  check(30, case30(), "object");
  check(31, case31(), "a,1");
  check(32, case32(), "a,1");
  check(33, case33(), "a,1");
  check(34, case34(), "b");
  check(35, case35(), "a,1");
  check(36, case36(), "a,1");
  check(37, case37(), "a,1");
  check(38, case38(), "a,1");
  check(39, case39(), "a,1");
  check(40, case40(), "a,11");
  check(41, case41(), "a,1");
  check(42, case42(), "A");
  check(43, case43(), "a");
  check(44, case44(), "");
  check(45, case45(), "");
  check(46, case46(), "");
  check(47, case47(), "");
  check(48, case48(), "");
  check(49, case49(), "");
  check(50, case50(), "a,11");
  check(51, case51(), "a,b,12");
  check(52, case52(), "a,1object");
  check(53, case53(), "A,Z1");
  check(54, case54(), "a,1");
  check(55, case55(), "a,1");
  check(56, case56(), "a,1");
  check(57, case57(), "a,1");
  check(58, case58(), "a,1,1");
  check(59, case59(), "a,1,1,0");
  check(60, case60(), "A,Z");
  check(61, case61(), "Aa1");
  check(62, case62(), "Aaa");
  check(63, case63(), "Aa1");
  check(64, case64(), "A,B1");
  check(65, case65(), "Aa1");
  check(66, case66(), "Aa,11");
  check(67, case67(), "b1");
  check(68, case68(), "a,11");
  check(69, case69(), "q,1");
  check(70, case70(), "q,1");
  check(71, case71(), "a,1");
  check(72, case72(), "a,1");
  check(73, case73(), "Aa,1");
  check(74, case74(), "A1");
  check(75, case75(), "Aa,1");
  check(76, case76(), "Aa,1");
  check(77, case77(), "1");
  check(78, case78(), "00");
  check(79, case79(), "A");
  check(80, case80(), "10");
  check(81, case81(), "0010");
  check(82, case82(), "11true0");
  check(83, case83(), "00");
  check(84, case84(), "1");
  return String(failed);
}
