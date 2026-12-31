// result: n41; ntrue; nundefined; no; n21; 2; 2; 1; true; 25315truetrue; 51; 1none; 13; 1true; 4none; 7nullnull; true1
// trusts its guards: a guard stands for a package's declarations.
// A predicate whose type intersects its own class (I-648), and a guard to a
// mapped type of a built-in class's instance (I-598, INT-460).
class C_1 { n = 1; }
function is_1(x: unknown): x is C_1 & Readonly<Set<number>> { return x instanceof C_1; }
function f_1(x: unknown): string { if (is_1(x)) { return `${x.size}${x.n}`; } return "n"; }
function form1(): string { return f_1(1) + f_1(Object.assign(new C_1(), { size: 4 })); }
class C_2 { n = 1; }
function is_2(x: unknown): x is C_2 & Readonly<Set<number>> { return x instanceof C_2; }
function f_2(x: unknown): string { if (is_2(x)) { return `${x.has(1)}`; } return "n"; }
function form2(): string { return f_2(1) + f_2(Object.assign(new C_2(), { size: 4, has: (n: number) => n > 0 })); }
class C_3 { n = 1; }
function is_3(x: unknown): x is C_3 & Partial<Set<number>> { return x instanceof C_3; }
function f_3(x: unknown): string { if (is_3(x)) { return `${x.size}`; } return "n"; }
function form3(): string { return f_3(1) + f_3(new C_3()); }
class C_4 { n = 1; m(): string { const t = this; return is_4(t) ? `${t.size}` : "no"; } }
function is_4(x: unknown): x is Readonly<Set<number>> { return x instanceof Set; }
function form4(): string { return new C_4().m(); }
class C_5 { n = 1; }
class D_5 { k = 2; }
function is_5(x: unknown): x is C_5 & Readonly<D_5> { return x instanceof C_5; }
function f_5(x: unknown): string { if (is_5(x)) { return `${x.k}${x.n}`; } return "n"; }
function form5(): string { return f_5(1) + f_5(Object.assign(new C_5(), new D_5())); }
class Opt_6 { v: number | undefined = 1; isSome(): this is Opt_6 & { v: number } { return this.v !== undefined; } }
function form6(): number { const o = new Opt_6(); return o.isSome() ? o.v + 1 : 0; }
class Opt_7 { v: number | undefined = 1; isSome(x: unknown): x is Opt_7 & { v: number } { return x instanceof Opt_7 && x.v !== undefined; } }
function form7(): number { const o = new Opt_7(); const q: unknown = o; return o.isSome(q) ? q.v + 1 : 0; }
class Opt_8 { v: number | undefined = 1; m(): Opt_8 & { v: number } { return this as Opt_8 & { v: number }; } }
function form8(): number { const o = new Opt_8(); return o.m().v; }
class Node1_9 { next: Node1_9 | undefined = undefined; hasNext(): this is { next: Node1_9 } { return this.next !== undefined; } isSelf(): this is this { return true; } }
function form9(): string { const n = new Node1_9(); n.next = new Node1_9(); let c = "f"; if (n.hasNext()) { c = `${n.isSelf()}`; } return c; }
class Opt_10 { v: number | undefined = 1; get w(): number { return 5; } isSome(): this is Opt_10 & { v: number } { return this.v !== undefined; } add(n: number): number { return (this.v ?? 0) + n; } }
function form10(): string { const o = new Opt_10(); if (o.isSome()) { const { v, w } = o; return `${o.v + 1}${o.w}${o.add(2)}${v}${w}${o instanceof Opt_10}${o.isSome()}`; } return "n"; }
class Opt_11 { v: number | undefined = 1; isSome(): this is Opt_11 & { v: number } { return this.v !== undefined; } }
function g_11(o: Opt_11 & { v: number }): number { o.v = 4; o.v++; return o.v; }
function form11(): string { const o = new Opt_11(); if (o.isSome()) { return `${g_11(o)}${Object.keys(o).length}`; } return "n"; }
class Opt_12 { v: number | undefined = 1; isSome(): this is Opt_12 & { v: number } { return this.v !== undefined; } }
class Sub_12 extends Opt_12 { override isSome(): this is Opt_12 & { v: number } { return this.v === 7; } }
function form12(): string { const o: Opt_12 = new Sub_12(); const xs: Opt_12[] = [new Opt_12(), o]; return xs.filter(x => x.isSome()).length + `${o.isSome() ? o.v : "none"}`; }
class Node1_13 { next: Node1_13 | undefined = undefined; val = 1; hasNext(): this is { next: Node1_13 } { return this.next !== undefined; } isSelf(): this is this { return true; } }
function form13(): string { const n = new Node1_13(); n.next = new Node1_13(); n.next.val = 2; let s = 0; let at: Node1_13 = n; while (at.hasNext()) { s += at.val; if (at.isSelf()) { s += 10; } at = at.next; } return `${s + at.val}`; }
class Opt_14 { v: number | undefined = 1; m(): (Opt_14 & { v: number }) | null { return this.v !== undefined ? (this as Opt_14 & { v: number }) : null; } }
function form14(): string { const o = new Opt_14(); const r = o.m(); return r ? `${r.v}${r.m() === r}` : "n"; }
class B_15<T> { v: T | undefined; constructor(v?: T) { this.v = v; } has(): this is B_15<T> & { v: T } { return this.v !== undefined; } }
function form15(): string { const b = new B_15<number>(3); const c = new B_15<string>(); return `${b.has() ? b.v + 1 : "n"}${c.has() ? c.v : "none"}`; }
class A_16 { v: number | undefined = 1; toB(): (B_16 & { w: number }) | null { return null; } }
class B_16 { w: number | undefined = 2; toA(): (A_16 & { v: number }) | null { return null; } }
function f_16(a: A_16 & { v: number }, b: B_16 & { w: number }): string { return `${a.v + b.w}${a.toB()}${b.toA()}`; }
function form16(): string { return f_16(Object.assign(new A_16(), { v: 3 }), Object.assign(new B_16(), { w: 4 })); }
class Opt_17 { v: number | undefined = 1; k: { p: (Opt_17 & { v: number }) | null } = { p: null }; }
function f_17(o: Opt_17 & { v: number }): string { o.k.p = o; return `${o.k.p === o}${o.v}`; }
function form17(): string { return f_17(Object.assign(new Opt_17(), { v: 1 })); }
function main(): string {
  return [
    form1(),
    form2(),
    form3(),
    form4(),
    form5(),
    form6(),
    form7(),
    form8(),
    form9(),
    form10(),
    form11(),
    form12(),
    form13(),
    form14(),
    form15(),
    form16(),
    form17(),
  ].join("; ");
}
