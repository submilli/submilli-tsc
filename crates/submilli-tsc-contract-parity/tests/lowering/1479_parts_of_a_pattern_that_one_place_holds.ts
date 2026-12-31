// result: 0
// The part of a literal that a pattern's target takes, held by no other place at another
// type (PRF-372, D-1913 to D-1916): what is written through the wider type is what is read
// there. Each program is one that tests/shared_parts.rs of the product accepts, with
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
type K = "a" | "b";
type SN = string | number;
function upper(xs: string[]): string {
  return xs.map((x) => x.toUpperCase()).join();
}
// A part that no place sees otherwise.
function case1(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    ({ x: a } = { x: ["a"] }); a.push(1); return a.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case2(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    ({ x: a, y: b } = { x: ["a"], y: ["b"] }); a.push(1); return upper(b);
  }
  return run(true);
}
// A part that no place sees otherwise.
function case3(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: SN[] = []; [a, c] = [["a"], ["b"]]; a.push(1); c.push(2); return a.join() + c.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case4(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let r: { y: string[] } = { y: [] }; ({ x: a, ...r } = { x: ["a"], y: ["b"] }); a.push(1); return upper(r.y);
  }
  return run(true);
}
// A part that no place sees otherwise.
function case5(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s = ""; for ({ x: a } of [{ x: ["a"] }]) { a.push(1); s += a.join(); } return s;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case6(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const e: { x?: string[] } = {}; ({ x: b = ["p"], x: b = ["q"] } = e); return upper(b);
  }
  return run(true);
}
// A part that no place sees otherwise.
function case7(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: SN[] = []; ({ x: a, x: c } = { x: ["a"] }); a.push(1); return c.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case8(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: readonly SN[] = []; ({ x: b, x: c } = { x: ["a"] }); b.push("z"); return c.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case9(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: readonly SN[] = []; ({ x: a, x: c } = { x: ["a"] }); a.push(1); return c.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case10(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: SN[] | null = null; ({ x: a, x: c } = { x: ["a"] }); a.push(1); return c.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case11(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: string[] = []; ({ x: b, x: c } = { x: [] }); b.push("z"); return upper(c);
  }
  return run(true);
}
// A part that no place sees otherwise.
function case12(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: { y: SN[] } = { y: [] }; ({ x: o, x: { y: a } } = { x: { y: ["a"] } }); a.push(1); return o.y.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case13(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: [number, SN[]] = [0, []]; let n = 0; ({ x: o, x: [n, a] } = { x: [1, ["a"]] }); a.push(n); return o[1].join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case14(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: { y: SN[]; z: string } = { y: [], z: "" }; let r: { z: string } = { z: "" }; ({ x: o, x: { y: a, ...r } } = { x: { y: ["a"], z: "k" } }); a.push(1); return o.y.join() + r.z;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case15(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: { v: number; t?: string } = { v: 0 }; let p: { v: number } = { v: 0 }; ({ x: o, x: p } = { x: { v: 1 } }); o.t = "s"; return `${p.v}`;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case16(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: { v: number; t?: string } = { v: 0 }; const c = ({ x: o } = { x: { v: 1 } }); o.t = "s"; return `${c.x.v}`;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case17(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let f: () => SN[] = () => []; let g: () => string[] = () => []; ({ x: f, x: g } = { x: () => ["q"] }); f().push(1); return upper(g());
  }
  return run(true);
}
// A part that no place sees otherwise.
function case18(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    w && ({ x: a } = { x: ["a"] }); a.push(1); return a.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case19(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    if ({ x: a } = { x: ["a"] }) a.push(1); return a.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case20(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    for ({ x: a } = { x: ["a"] }; a.length < 3; ) a.push(1); return a.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case21(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const run = (f: () => void) => { f(); }; run(() => ({ x: a } = { x: ["a"] })); a.push(1); return a.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case22(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const run = (f: () => void) => { f(); }; run(() => { return ({ x: a } = { x: ["a"] }); }); a.push(1); return a.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case23(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: a } = { x: ["a"] }) === null; a.push(1); return `${c}`;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case24(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: number[] = []; const d = ({ x: a, y: c } = { x: ["a"], y: [1] }).y; a.push(1); return `${d.length}`;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case25(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const n = ({ x: a } = { x: ["a"] }).x.length; a.push(1); return `${n}`;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case26(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: string[] = []; const [, d] = ([a, c] = [["a"], ["b"]]); a.push(1); return upper(d);
  }
  return run(true);
}
// A part that no place sees otherwise.
function case27(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: string[] = []; [, b] = [a, c] = [["a"], ["b"]]; a.push(1); return upper(b);
  }
  return run(true);
}
// A part that no place sees otherwise.
function case28(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: a } = { x: ["a"] }).x[0]; a.push(1); return `${c}`;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case29(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: a } = { x: ["a"] })?.x?.[0]!; a.push(1); return c;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case30(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const i = 0; const c = ({ x: a } = { x: ["a"] }).x[i]!; a.push(1); return c;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case31(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let i = 0; const c = ({ x: a } = { x: ["a", "b"] }).x[i + 1]!; const d = ({ x: a } = { x: ["a"] }).x[i++]!; a.push(1); return c + d;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case32(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: a } = { x: ["a", "b"] }).x[a.length - 1]; const d = ({ x: a } = { x: ["a", "b"] }).x.join(`${1} `); a.push(1); return `${c}${d}`;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case33(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: a } = { x: ["a"] }).x.at(-1)!; a.push(1); return c;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case34(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: a } = { x: ["a"] }).x.join(); a.push(1); return c;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case35(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: a } = { x: ["a"] }).x.indexOf("a"); a.push(1); return `${c}`;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case36(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = `${({ x: a } = { x: ["a"] }).x[0]}`; a.push(1); return c;
  }
  return run(true);
}
// A part that no place sees otherwise.
function case37(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    for (const k in ({ x: a } = { x: ["a"] })) { a.push(k); } return a.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case38(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    switch (({ x: a } = { x: ["a"] })) { default: a.push(1); } return a.join();
  }
  return run(true);
}
// A part that no place sees otherwise.
function case39(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ([b] = [[]]); b.push("z"); return `${c.length}`;
  }
  return run(true);
}
// A cast in a part.
function case40(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    ({ x: b } = { x: ["a"] as K[] }); b.push("z"); return upper(b);
  }
  return run(true);
}
// A cast in a part.
function case41(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: string[] = []; [b, c] = [["a"] as K[], ["b"] as K[]]; b.push("z"); return upper(b) + upper(c);
  }
  return run(true);
}
// A cast in a part.
function case42(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let o: { v: string } = { v: "" }; for (o of [{ v: "a" } as { v: K }]) { o.v = "z"; } return o.v;
  }
  return run(true);
}
// A cast in a part.
function case43(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    for ({ x: b } of [{ x: ["a"] as K[] }]) { b.push("z"); } return upper(b);
  }
  return run(true);
}
// A cast in a part.
function case44(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    ({ x: b = ["d"] } = { x: ["a"] as K[] }); b.push("z"); return upper(b);
  }
  return run(true);
}
// A cast in a part.
function case45(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: string[] = []; ({ x: b, x: c } = { x: ["a"] as K[] }); b.push("z"); return upper(c);
  }
  return run(true);
}
// A cast in a part.
function case46(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    ({ x: b } = { x: ["a"] } as { x: K[] }); b.push("z"); return upper(b);
  }
  return run(true);
}
// A member of a made value.
function case47(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = () => ({ x: ["a"] }); ({ x: a } = mk()); a.push(1); return a.join();
  }
  return run(true);
}
// A member of a made value.
function case48(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = () => ({ x: { y: ["a"] } }); ({ x: { y: a } } = mk()); a.push(1); return a.join();
  }
  return run(true);
}
// A member of a made value.
function case49(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const o = { x: ["a"] }; ({ x: a } = o); a.push(1); return a.join();
  }
  return run(true);
}
// A member of a made value.
function case50(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: SN[] = []; const o = { x: ["a"] }; ({ x: a, x: c } = o); a.push(1); return c.join();
  }
  return run(true);
}
// A member of a made value.
function case51(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const l = [{ x: ["a"] }]; for ({ x: a } of l) { a.push(1); } return a.join();
  }
  return run(true);
}
// A member of a made value.
function case52(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = () => (w ? { x: ["q"] } : { x: undefined }); ({ x: a = ["d"] } = mk()); a.push(1); return a.join();
  }
  return run(true);
}
// An assignment's value.
function case53(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { y: string[] } = { y: [] }; [{ y: b }] = [(s = { y: ["a"] })]; s.y.push("z"); return upper(b);
  }
  return run(true);
}
// An assignment's value.
function case54(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { y: SN[] } = { y: [] }; let c: readonly SN[] = []; [{ y: c }] = [(s = { y: ["a"] })]; s.y.push(1); return c.join();
  }
  return run(true);
}
// An assignment's value.
function case55(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: { y: SN } = { y: 1 }; let c = ""; [{ y: c }] = [(s = { y: "a" })]; s.y = 2; return c;
  }
  return run(true);
}
// A chain whose use is of another part.
function case56(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let n = 0; [, n] = [a] = [["a"], 3]; a.push(n); return a.join();
  }
  return run(true);
}
// A chain whose use is of another part.
function case57(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let n = 0; const m = ([, n] = [a] = [["a"], 3])[1]; a.push(m); return a.join();
  }
  return run(true);
}
// A chain whose use is of another part.
function case58(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let n = 0; const run = (f: () => void) => { f(); }; run(() => ([, n] = [a] = [["a"], 3])); a.push(n); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case59(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const h: () => void = (() => ({ x: a } = { x: ["a"] })) satisfies () => void; h(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case60(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const h: { on: () => void } = { on: () => ({ x: a } = { x: ["a"] }) } satisfies { on: () => void }; h.on(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case61(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const h: (() => void)[] = [() => ({ x: a } = { x: ["a"] })] satisfies (() => void)[]; h[0]!(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case62(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: () => void = () => {}; s = () => ({ x: a } = { x: ["a"] }); s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case63(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: () => void = () => {}; w && (s = () => ({ x: a } = { x: ["a"] })); s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case64(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: () => void = () => {}; void (s = () => ({ x: a } = { x: ["a"] })); s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case65(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: (() => void) | null = null; if (s = w ? () => ({ x: a } = { x: ["a"] }) : null) s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case66(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: () => void = () => {}; if ((s = () => ({ x: a } = { x: ["a"] })) !== null) s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case67(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: () => void = () => {}; for (s = () => ({ x: a } = { x: ["a"] }); a.length < 1; ) s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case68(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let n = 0; let s: () => void = () => {}; n = 1, s = () => ({ x: a } = { x: ["a"] }); s(); a.push(n); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case69(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: () => void = () => {}; let v: () => void = () => {}; s = v = () => ({ x: a } = { x: ["a"] }); s(); v(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case70(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: () => void = () => {}; [1].forEach(() => (s = () => ({ x: a } = { x: ["a"] }))); s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case71(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: (() => void) | null = null; s ??= () => ({ x: a } = { x: ["a"] }); s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case72(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let s: () => void = () => {}; const v: { on?: () => void } = {}; ({ on: s = () => ({ x: a } = { x: ["a"] }) } = v); s(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case73(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const f = (g: () => void = () => ({ x: a } = { x: ["a"] })) => { g(); }; f(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case74(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const h: { on: () => void } = { ...{ on: () => ({ x: a } = { x: ["a"] }) } }; h.on(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case75(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    function mk(): () => void { return () => ({ x: a } = { x: ["a"] }); } mk()(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case76(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    function mk(): { on: () => void } { return { on: () => ({ x: a } = { x: ["a"] }) }; } mk().on(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case77(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    function mk(): (() => void)[] { return [() => { return ({ x: a } = { x: ["a"] }); }]; } mk()[0]!(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case78(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const h = (() => ({ x: a } = { x: ["a"] })) as () => void; h(); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case79(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const run = (f: () => void) => { f(); }; run(() => (() => ({ x: a } = { x: ["a"] }))()); a.push(1); return a.join();
  }
  return run(true);
}
// A function of a place whose result is void.
function case80(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const h = { on: (): void => { ({ x: a } = { x: ["a"] }); } } satisfies { on: () => void }; h.on(); a.push(1); return a.join();
  }
  return run(true);
}
// A place of unknown.
function case81(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c: unknown = ({ x: a } = { x: ["a"] }); a.push(1); return c === null ? "" : a.join();
  }
  return run(true);
}
// A place of unknown.
function case82(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: unknown = null; c = { x: a } = { x: ["a"] }; a.push(1); return c === null ? "" : a.join();
  }
  return run(true);
}
// A place of unknown.
function case83(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: unknown = null; let d: unknown = null; d = c = { x: a } = { x: ["a"] }; a.push(1); return c === d ? a.join() : "";
  }
  return run(true);
}
// A place of unknown.
function case84(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: unknown = null; const e: { y?: number } = {}; ({ y: c = ({ x: a } = { x: ["a"] }) } = e); a.push(1); return c === null ? "" : a.join();
  }
  return run(true);
}
// A place of unknown.
function case85(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: unknown = null; const e: number[] = []; [c = ({ x: a } = { x: ["a"] })] = e; a.push(1); return c === null ? "" : a.join();
  }
  return run(true);
}
// A place of unknown.
function case86(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const l: unknown[] = []; l.push({ x: a } = { x: ["a"] }); a.push(1); return a.join();
  }
  return run(true);
}
// A place of unknown.
function case87(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const f = (x: string, ...xs: unknown[]) => x + String(xs.length); f("q", { x: a } = { x: ["a"] }); a.push(1); return a.join();
  }
  return run(true);
}
// A place of unknown.
function case88(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const h: () => unknown = () => ({ x: a } = { x: ["a"] }); h(); a.push(1); return a.join();
  }
  return run(true);
}
// A place of unknown.
function case89(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: a } = { x: ["a"] }) instanceof Array; a.push(1); return `${c}`;
  }
  return run(true);
}
// A default on the way.
function case90(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ({ x: { y: a } = { y: ["p"] } } = { x: undefined }); a.push(1); return c.x === undefined ? a.join() : "";
  }
  return run(true);
}
// A default on the way.
function case91(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const c = ([{ y: a } = { y: ["p"] }] = [undefined]); a.push(1); return `${c.length}`;
  }
  return run(true);
}
// A default on the way.
function case92(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const f = (e: { x?: { y: SN[] } }) => ({ x: { y: a } = { y: ["p"] } } = e); f({ x: { y: [2] } }); a.push(1); return a.join();
  }
  return run(true);
}
// A default on the way.
function case93(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    let c: SN[] = []; ({ x: { y: a } = { y: ["p"] }, x: { y: c } = { y: ["q"] } } = { x: undefined }); a.push(1); return c.join();
  }
  return run(true);
}
// A default on the way.
function case94(): string {
  function run(w: boolean): string {
    let a: SN[] = [];
    let b: string[] = [];
    const mk = () => ({ x: w ? { y: ["r"] } : undefined }); ({ x: { y: a } = { y: ["p"] } } = mk()); a.push(1); return a.join();
  }
  return run(true);
}
function main(): string {
  check(1, case1(), "a,1");
  check(2, case2(), "B");
  check(3, case3(), "a,1b,2");
  check(4, case4(), "B");
  check(5, case5(), "a,1");
  check(6, case6(), "Q");
  check(7, case7(), "a,1");
  check(8, case8(), "a,z");
  check(9, case9(), "a,1");
  check(10, case10(), "a,1");
  check(11, case11(), "Z");
  check(12, case12(), "a,1");
  check(13, case13(), "a,1");
  check(14, case14(), "a,1k");
  check(15, case15(), "1");
  check(16, case16(), "1");
  check(17, case17(), "Q");
  check(18, case18(), "a,1");
  check(19, case19(), "a,1");
  check(20, case20(), "a,1,1");
  check(21, case21(), "a,1");
  check(22, case22(), "a,1");
  check(23, case23(), "false");
  check(24, case24(), "1");
  check(25, case25(), "1");
  check(26, case26(), "B");
  check(27, case27(), "B");
  check(28, case28(), "a");
  check(29, case29(), "a");
  check(30, case30(), "a");
  check(31, case31(), "ba");
  check(32, case32(), "ba1 b");
  check(33, case33(), "a");
  check(34, case34(), "a");
  check(35, case35(), "0");
  check(36, case36(), "a");
  check(37, case37(), "a,x");
  check(38, case38(), "a,1");
  check(39, case39(), "1");
  check(40, case40(), "A,Z");
  check(41, case41(), "A,ZB");
  check(42, case42(), "z");
  check(43, case43(), "A,Z");
  check(44, case44(), "A,Z");
  check(45, case45(), "A,Z");
  check(46, case46(), "A,Z");
  check(47, case47(), "a,1");
  check(48, case48(), "a,1");
  check(49, case49(), "a,1");
  check(50, case50(), "a,1");
  check(51, case51(), "a,1");
  check(52, case52(), "q,1");
  check(53, case53(), "A,Z");
  check(54, case54(), "a,1");
  check(55, case55(), "a");
  check(56, case56(), "a,3");
  check(57, case57(), "a,3");
  check(58, case58(), "a,3");
  check(59, case59(), "a,1");
  check(60, case60(), "a,1");
  check(61, case61(), "a,1");
  check(62, case62(), "a,1");
  check(63, case63(), "a,1");
  check(64, case64(), "a,1");
  check(65, case65(), "a,1");
  check(66, case66(), "a,1");
  check(67, case67(), "a,1");
  check(68, case68(), "a,1");
  check(69, case69(), "a,1");
  check(70, case70(), "a,1");
  check(71, case71(), "a,1");
  check(72, case72(), "a,1");
  check(73, case73(), "a,1");
  check(74, case74(), "a,1");
  check(75, case75(), "a,1");
  check(76, case76(), "a,1");
  check(77, case77(), "a,1");
  check(78, case78(), "a,1");
  check(79, case79(), "a,1");
  check(80, case80(), "a,1");
  check(81, case81(), "a,1");
  check(82, case82(), "a,1");
  check(83, case83(), "a,1");
  check(84, case84(), "a,1");
  check(85, case85(), "a,1");
  check(86, case86(), "a,1");
  check(87, case87(), "a,1");
  check(88, case88(), "a,1");
  check(89, case89(), "false");
  check(90, case90(), "p,1");
  check(91, case91(), "1");
  check(92, case92(), "2,1");
  check(93, case93(), "q");
  check(94, case94(), "r,1");
  return String(failed);
}
