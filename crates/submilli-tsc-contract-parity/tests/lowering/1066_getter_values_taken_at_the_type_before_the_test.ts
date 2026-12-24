// result: [null,null,"null","nn",null,null,null,"nul","nul",false,"nn","[null,1]","{\"a\":null}","null",false,"b",2,"none"]
// A getter that gives another value at each read, whose value past a test is
// used where the type before the test is taken (PRF-030, I-857): stored in a
// variable or a property whose every read takes it, returned by a function
// expression of no return type, held in a literal, compared.
class H { last: string | null = null; put(xs: (string | null)[], ys: (string | null)[]): void { if (xs[0] !== null) { ys[0] = null; this.last = xs[0]; } } }
class C { n: number = 0; get g(): string | null { this.n = this.n + 1; return this.n % 2 === 1 ? "a" : null; } }
type R = { ok: true; v: string | null } | { ok: false; e: string };
type S = { kind: "a"; n: number; s: string } | { kind: "b"; q: string; n: number };
class D { n: number = 0; get s(): S { this.n = this.n + 1; return this.n % 2 === 1 ? { kind: "a", n: 1, s: "s" } : { kind: "b", q: "q", n: 2 }; } }
function r(c: C): R { if (c.g !== null) { return { ok: true, v: c.g }; } return { ok: false, e: "" }; }
function store(c: C): string { let u: string | null = "z"; if (c.g !== null) { u = c.g; } if (u !== null) { return "s" + u; } return "null"; }
function store2(c: C): string { if (c.g !== null) { const t: string | null = c.g; return idd(t); } return "no"; }
function store3(c: C): string | null { if (c.g !== null) { const t: string | null = c.g; return t; } return "no"; }
function store4(c: C, h: H): string | null { if (c.g !== null) { h.last = c.g; const z: string | null = h.last; return z; } return "no"; }
function arrow(c: C): string | null { const h: () => string | null = () => { if (c.g !== null) { return c.g; } return "x"; }; return h(); }
function call(f: () => string | null): string { return f() ?? "nul"; }
function arrow3(c: C): string { return call(() => { if (c.g !== null) { return c.g; } return "x"; }); }
function arrow4(c: C): string { return call(function () { if (c.g !== null) { return c.g; } return "x"; }); }
function some(c: C): boolean { return [1].some(() => { if (c.g !== null) { return c.g; } return "z"; }); }
function idd(x: string | null): string { return x ?? "nn"; }
function sat(c: C): string { if (c.g !== null) { return idd(c.g satisfies string | null); } return "x"; }
function json(c: C): string { if (c.g !== null) { return JSON.stringify([c.g, 1]); } return ""; }
function json2(c: C): string { if (c.g !== null) { return JSON.stringify({ a: c.g }); } return ""; }
function pat(c: C): string { let u: unknown = 1; if (c.g !== null) { ({ g: u } = c); } return String(u); }
function kind(c: D): boolean { if (c.s.kind === "a") { return c.s.kind === "a"; } return true; }
function kind2(c: D): string { if (c.s.kind === "a") { return `${c.s.kind}`; } return "x"; }
function kind3(c: D): number { if (c.s.kind === "a") { return c.s.n; } return 0; }
function rec(c: C, m: Record<string, string | null>, k: string): string { if (c.g !== null) { m[k] = c.g; } return m[k] ?? "none"; }
function main(): string {
  const h = new H(); const xs: (string | null)[] = ["a"]; h.put(xs, xs);
  const x = r(new C());
  return JSON.stringify([h.last, x.ok ? x.v : "e", store(new C()), store2(new C()), store3(new C()), store4(new C(), h), arrow(new C()), arrow3(new C()), arrow4(new C()), some(new C()), sat(new C()), json(new C()), json2(new C()), pat(new C()), kind(new D()), kind2(new D()), kind3(new D()), rec(new C(), {}, "k")]);
}
