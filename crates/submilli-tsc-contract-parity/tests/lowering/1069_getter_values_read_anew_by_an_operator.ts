// result: ["d",5,"e",null,null,"z",4,"b",5,"[{\"v\":null}]",null,"p","7","f",true]
// A getter that gives another value at each read, tested, then the left
// operand of an operator that its narrowed type would decide, or the receiver
// of a field that every class of its type has (PRF-031, I-857): the read's
// value is taken as the getter gives it.
class C { n: number = 0; get g(): string | null { this.n = this.n + 1; return this.n % 2 === 1 ? "a" : null; } }
class A { k: string = "a"; w: number = 1; }
class B { k: string = "b"; z: number = 2; }
class D { n: number = 0; get s(): A | B { this.n = this.n + 1; return this.n % 2 === 1 ? new A() : new B(); } }
class P { v: number = 5; }
class Q extends P { u: number = 6; }
class E { n: number = 0; get p(): P { this.n = this.n + 1; return this.n % 2 === 1 ? new Q() : new P(); } }
class F { n: number = 0; get e(): string { this.n = this.n + 1; return this.n % 2 === 1 ? "x" : ""; } }
function co(c: C): string { if (c.g !== null) { return c.g ?? "d"; } return "n"; }
function co2(c: C): string | number { if (c.g !== null) { const t: string | number = c.g ?? 5; return t; } return "n"; }
function or(c: C): string { if (c.g) { return c.g || "e"; } return "n"; }
function and(c: C): string | null { if (c.g !== null) { return c.g && "yes"; } return "n"; }
function and2(c: C): string | null { if (c.g) { return c.g && "yes"; } return "n"; }
function nest(c: C, q: string | null): string { if (c.g !== null) { return (c.g ?? q) ?? "z"; } return "n"; }
function len(c: C): number { if (c.g !== null) { return (c.g ?? "four").length; } return 0; }
function shared(d: D): string { if (d.s instanceof A) { return d.s.k; } return "n"; }
function sub(e: E): number { if (e.p instanceof Q) { return e.p.v; } return 0; }
function lit(c: C, b: boolean): string { if (c.g !== null) { return JSON.stringify(b ? [{ v: c.g }] : []); } return "n"; }
function opAnd(c: C, q: string | null): string | null { if (c.g !== null) { return (c.g ?? q) && "r"; } return "n"; }
function inParentheses(c: C): string { if (c.g !== null) { return ((c.g)) ?? "p"; } return "n"; }
function opOr(c: C): string { if (c.g !== null) { return `${(c.g ?? 7) || "x"}`; } return "n"; }
function tested(c: C): string { if (c.g !== null) { if (c.g || c.n > 100) { return "t"; } return "f"; } return "n"; }
function negated(c: C): boolean { if (c.g !== null) { return !(c.g && c.n > 0); } return true; }
function main(): string {
  return JSON.stringify([co(new C()), co2(new C()), or(new C()), and(new C()), and2(new C()), nest(new C(), null), len(new C()), shared(new D()), sub(new E()), lit(new C(), true), opAnd(new C(), null), inParentheses(new C()), opOr(new C()), tested(new C()), negated(new C())]);
}
