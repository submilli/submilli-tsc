// result: 2; 2; 2; 1t; 1,1; 0; 1t11; 3; 12; truefalse; 12; 42; 1t7u; 12; true2false1; number; 1; 1; 11t12; 43t; 3s; 32; 3q; 39; 2; 23; 23; 23; 4true; 1
// Generic forms over a built-in class's instance beside another's, script
// interfaces that extend a class, and a pattern's key of several names off
// them (I-598, INT-460).
type El_1<X> = X extends Set<infer E> ? Set<E> : never;
function a_1<X extends Set<number>>(m: El_1<X> | Set<string>): number { return m.size; }
function form1(): number { return a_1<Set<number>>(new Set(["a", "b"])); }
function a_2<T extends Set<number>>(m: NoInfer<T> | Set<string>): number { return m.size; }
function form2(): number { return a_2<Set<number>>(new Set(["a", "b"])); }
function a_3<T extends Set<number>>(m: (T & {}) | Set<string>): number { return m.size; }
function form3(): number { return a_3<Set<number>>(new Set([1, 2])); }
interface M_4 extends Map<string, number> { tag: string }
function f_4(m: M_4): string { const { size, tag } = m; return `${size}${tag}`; }
function form4(): string { const m = Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" }); return f_4(m); }
interface M_5 extends Map<string, number> { tag: string }
function f_5(m: M_5 | Set<number>): string { return `${m.size},${m["size"]}`; }
function form5(): string { return f_5(new Set([1])); }
function f_6<O extends { s: Set<number> }>(m: O["s"] | Set<string>): number { m.clear(); return m.size; }
function form6(): number { return f_6<{ s: Set<number> }>(new Set([1])); }
interface M_7 extends Map<string, number> { tag: string }
function f_7(m: M_7): string { return `${m.size}${m.tag}${m.get("a")}${m["size"]}`; }
function form7(): string { const m = Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" }); return f_7(m); }
interface M_8 extends Map<string, number> { tag: string }
function f_8<T extends M_8>(m: T | Set<string>): number { return m.size; }
function form8(): number { const m = Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" }); return f_8<M_8>(m) + f_8<M_8>(new Set(["a", "b"])); }
interface M_9 extends Map<string, number> { tag: string }
function f_9(m: M_9 | Set<string>): string { const { size } = m; return `${size}`; }
function form9(): string { const m = Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" }); return f_9(m) + f_9(new Set(["a", "b"])); }
interface M_10 extends Map<string, number> { tag: string }
function f_10(m: M_10 | Set<string>): string { return `${m.has("a")}`; }
function form10(): string { const m = Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" }); return f_10(m) + f_10(new Set(["b"])); }
class C_11 { n = 1; get size(): number { return this.n; } }
interface D_11 extends C_11 { tag: string }
function f_11(m: D_11 | Set<string>): string { return `${m.size}`; }
function form11(): string { return f_11(Object.assign(new C_11(), { tag: "t" })) + f_11(new Set(["b", "c"])); }
class C_12 { n = 1; get size(): number { return this.n; } }
interface D_12 extends C_12 { tag: string }
function f_12(m: D_12 | Set<string>): string { return `${m.size}`; }
function form12(): string { return f_12({ n: 3, size: 4, tag: "t" }) + f_12(new Set(["b", "c"])); }
interface M_13 extends Map<string, number> { tag: string }
function f_13(m: M_13 | { size: number; tag: string }): string { return `${m.size}${m.tag}`; }
function form13(): string { const m = Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" }); return f_13(m) + f_13({ size: 7, tag: "u" }); }
class C_14 { n = 1; get size(): number { return this.n; } }
function f_14<T extends C_14>(m: (T & {}) | Set<string>): string { return `${m.size}`; }
function form14(): string { return f_14<C_14>(new C_14()) + f_14<C_14>(new Set(["b", "c"])); }
type El_15<X> = X extends Map<infer K, number> ? Map<K, number> : never;
function a_15<X extends Map<string, number>>(m: El_15<X> | Set<string>): string { return `${m.has("a")}${m.size}`; }
function form15(): string { return a_15<Map<string, number>>(new Set(["a", "b"])) + a_15<Map<string, number>>(new Map([["b", 1]])); }
function g_16<T extends Set<number>>(m: T | Set<string>, k: "size" | "has"): string { return typeof m[k]; }
function form16(): string { return g_16(new Set(["a"]), "size"); }
function g_17<T extends Set<number>>(m: T | Set<string>): string { const { size } = m; return `${size}`; }
function form17(): string { return g_17(new Set(["a"])); }
function g_18<T extends Set<number>>(m: T, k: "size"): string { const { [k]: v } = m; return `${v}`; }
function form18(): string { return g_18(new Set([1]), "size"); }
class C_19 { n = 1; get size(): number { return this.n; } m(): number { return this.n + 1; } }
interface D_19 extends C_19 { tag: string }
function f_19(m: D_19): string { const { n } = m; return `${m.size}${m.n}${m.tag}${n}${m.m()}`; }
function form19(): string { return f_19(Object.assign(new C_19(), { tag: "t" })); }
class C_20 { n = 1; get size(): number { return this.n; } }
interface D_20 extends C_20 { tag: string }
function f_20(m: D_20): string { return `${m.size}${m.n}${m.tag}`; }
function form20(): string { return f_20({ n: 3, size: 4, tag: "t" }); }
class C_21 { n = 1; }
interface D_21 extends C_21 { tag: string }
function f_21(m: D_21 | Set<string>): string { return m instanceof Set ? "s" : `${m.n}`; }
function form21(): string { return f_21({ n: 3, tag: "t" }) + f_21(new Set(["b", "c"])); }
class C_22 { size = 1; }
interface D_22 extends C_22 { tag: string }
function f_22(m: D_22 | Set<string>): string { return `${m.size}`; }
function form22(): string { return f_22({ size: 3, tag: "t" }) + f_22(new Set(["b", "c"])); }
class C_23 { size = 1; }
interface D_23 extends C_23 { tag: string }
function f_23(m: D_23 | { size: string }): string { return `${m.size}`; }
function form23(): string { return f_23({ size: 3, tag: "t" }) + f_23({ size: "q" }); }
class C_24 { size = 1; m(): number { return 1; } }
interface D_24 extends C_24 { tag: string }
function f_24(m: D_24): string { return `${m.size}${m.m()}`; }
function form24(): string { return f_24({ size: 3, tag: "t", m() { return 9; } }); }
function g_25<T extends { a: number; b: number }>(m: T | { a: number; b: number }, k: "a" | "b"): string { const { [k]: v } = m; return `${v}`; }
function form25(): string { return g_25({ a: 1, b: 2 }, "b"); }
class A_26 { x = 1; y = 2; }
class B_26 { x = 3; y = 4; }
function g_26<T extends A_26>(m: T | B_26, k: "x" | "y"): string { const { [k]: v } = m; return `${v}`; }
function form26(): string { return g_26(new A_26(), "y") + g_26(new B_26(), "x"); }
class A_27 { x = 1; y = 2; }
class B_27 { x = 3; y = 4; }
function g_27(m: A_27 | B_27, k: "x" | "y"): string { const { [k]: v } = m; return `${v}`; }
function form27(): string { return g_27(new A_27(), "y") + g_27(new B_27(), "x"); }
class A_28 { x = 1; y = 2; }
class B_28 { x = 3; y = 4; }
function g_28<T extends A_28>(m: T | B_28, k: "x" | "y"): string { const { [k]: v = 7 } = m; return `${v}`; }
function form28(): string { return g_28(new A_28(), "y") + g_28(new B_28(), "x"); }
class C_29 { n = 1; }
function f_29(x: C_29 & { size: number; has(n: number): boolean }): string { return `${x.size}${x.has(3)}`; }
function form29(): string { return f_29(Object.assign(new C_29(), { size: 4, has: (n: number) => n > 0 })); }
class Plain_30 { v = 1; }
function f_30<T extends { z: number }>(o: T & Plain_30): number { return o.v; }
class Z_30 extends Plain_30 { z = 3; }
function form30(): number { return f_30(new Z_30()); }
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
    form18(),
    form19(),
    form20(),
    form21(),
    form22(),
    form23(),
    form24(),
    form25(),
    form26(),
    form27(),
    form28(),
    form29(),
    form30(),
  ].join("; ");
}
