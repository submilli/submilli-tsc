// result: 12131[3]; 23242[3,null]; 000; 110undefined; 1; 2; 12131[1]; 0; 0; 0; undefinedundefined; 0undefined0; 1undefined1; 30; undefined0; 30; 17; 17; xt; 17; 10; 10; x0; 10; 1q; 1q; x2; 1q; 1ab; 1ab; xb; 1ab; 1ab; 1ab; xb; 1ab; 1ab7; 1ab7; xbt; 1ab7; 21; 21; truetrue5; 21function; 2; 2; s; 2; 1; 1b; 1; numbernumber,string,,8,s1,lit,1,a,3; number1,string1,1,4,s,number,string,lit,number2,stringq
// The value of a type parameter bounded by a class, or of a generic form or a
// read-only mapped type over one, beside another instance of the class, a
// match array or a tuple, and a rest pattern over `void` elements a call
// leaves out (I-512, I-598, INT-460).
function k_1(...z: unknown[]): number { return z.length; }
function f_1(...a: [number, void]): string { return `${k_1(...a)}${k_1(0, ...a)}${[...a].length}${[0, ...a, 1].length}${Object.keys(a).length}${JSON.stringify(a)}`; }
function g_1(n: number, ...a: [void, void]): string { const b = a; const c: [void, void] = [...a]; const [x, ...y] = b; return `${b.length}${c.length}${y.length}${a.map((q_1) => typeof q_1).join()}`; }
function h_1(...a: [number, void]): number { return m_1(...a); }
function m_1(...a: [number, void]): number { return a.length; }
function fwd_1(...a: [number, void]): string { return f_1(...a); }
function p_1(x: number, y: void, ...r: number[]): number { return r.length; }
function q_1(...a: [number, void]): number { return p_1(...a); }
class K_1 { n: number; constructor(...a: [void]) { this.n = a.length; } }
class S_1 extends K_1 { }
function form1(): string { return [f_1(3), f_1(3, undefined), g_1(1), g_1(1, undefined), h_1(2), h_1(2, undefined), fwd_1(1), q_1(4), new K_1().n, new S_1().n].join("; "); }
const w_2 = (...[x, y]: [void, void]): string => `${x}${y}`;
function z_2(...a: [x: void, y: void]): string { const f = (...b: [void, void]): number => b.length; return `${f(...a)}${a.at(0)}${a.slice(0).length}`; }
function gen_2<T extends unknown[]>(...a: [...T, void]): number { const [...r] = a; return r.length; }
function form2(): string { return [w_2(), z_2(), z_2(undefined)].join("; "); }
type V_3<A extends readonly unknown[]> = [string, ...A];
type W_3<A extends readonly unknown[]> = V_3<A>;
type X_3<A extends readonly unknown[]> = readonly [...W_3<A>];
interface L_3<T> extends Array<T> {}
interface RL_3<T> extends ReadonlyArray<T> {}
type Tup_3 = [number, string?];
interface TT_3 extends Tup_3 {}
const f_3 = (...a: [number, void]): string => { const [p, ...q] = a; return `${p}${q.length}`; };
const xs_3 = [1, 2];
function form3(): string { return `${f_3(3)}`; }
type V_4<A extends readonly unknown[]> = [string, ...A];
type W_4<A extends readonly unknown[]> = V_4<A>;
type X_4<A extends readonly unknown[]> = readonly [...W_4<A>];
interface L_4<T> extends Array<T> {}
interface RL_4<T> extends ReadonlyArray<T> {}
type Tup_4 = [number, string?];
interface TT_4 extends Tup_4 {}
class K_4 { s: string; constructor(n: number, ...a: [void, void]) { const h = (): string => { const [p, ...q] = a; return `${p}${q.length}`; }; this.s = h(); } }
const xs_4 = [1, 2];
function form4(): string { return `${new K_4(9).s}`; }
type V_5<A extends readonly unknown[]> = [string, ...A];
type W_5<A extends readonly unknown[]> = V_5<A>;
type X_5<A extends readonly unknown[]> = readonly [...W_5<A>];
interface L_5<T> extends Array<T> {}
interface RL_5<T> extends ReadonlyArray<T> {}
type Tup_5 = [number, string?];
interface TT_5 extends Tup_5 {}
class K_5 { f(...a: [number, void]): string { const [p, ...q] = a; return `${p}${q.length}`; } }
const xs_5 = [1, 2];
function form5(): string { return `${new K_5().f(3)}`; }
class A_6 { 0 = 1; 1 = "x"; }
function f_6<T extends A_6>(u: T | [number, string]): string { return `${u[0]}`; }
function form6(): string { return f_6<A_6>(new A_6()) + f_6<A_6>([7, "t"]); }
class A_7 { 0 = 1; 1 = "x"; }
function f_7<T extends A_7>(u: T | [number, string]): string { const { 0: z } = u; return `${z}`; }
function form7(): string { return f_7<A_7>(new A_7()) + f_7<A_7>([7, "t"]); }
class A_8 { 0 = 1; 1 = "x"; }
function f_8<T extends A_8>(u: T | [number, string]): string { const { 1: z = "d" } = u; return `${z}`; }
function form8(): string { return f_8<A_8>(new A_8()) + f_8<A_8>([7, "t"]); }
class A_9 { 0 = 1; 1 = "x"; }
function f_9<T extends A_9>(u: T | [number, string]): string { let z: unknown; ({ 0: z } = u); return `${z}`; }
function form9(): string { return f_9<A_9>(new A_9()) + f_9<A_9>([7, "t"]); }
class A_10 { 0 = 1; 1 = "x"; }
function f_10<T extends A_10>(u: T | Uint8Array): string { return `${u[0]}`; }
function form10(): string { return f_10<A_10>(new A_10()) + f_10<A_10>(new Uint8Array(2)); }
class A_11 { 0 = 1; 1 = "x"; }
function f_11<T extends A_11>(u: T | Uint8Array): string { const { 0: z } = u; return `${z}`; }
function form11(): string { return f_11<A_11>(new A_11()) + f_11<A_11>(new Uint8Array(2)); }
class A_12 { 0 = 1; 1 = "x"; }
function f_12<T extends A_12>(u: T | Uint8Array): string { const { 1: z = "d" } = u; return `${z}`; }
function form12(): string { return f_12<A_12>(new A_12()) + f_12<A_12>(new Uint8Array(2)); }
class A_13 { 0 = 1; 1 = "x"; }
function f_13<T extends A_13>(u: T | Uint8Array): string { let z: unknown; ({ 0: z } = u); return `${z}`; }
function form13(): string { return f_13<A_13>(new A_13()) + f_13<A_13>(new Uint8Array(2)); }
class A_14 { 0 = 1; 1 = "x"; }
function f_14<T extends A_14>(u: T | (string | number)[]): string { return `${u[0]}`; }
function form14(): string { return f_14<A_14>(new A_14()) + f_14<A_14>(["q", 2]); }
class A_15 { 0 = 1; 1 = "x"; }
function f_15<T extends A_15>(u: T | (string | number)[]): string { const { 0: z } = u; return `${z}`; }
function form15(): string { return f_15<A_15>(new A_15()) + f_15<A_15>(["q", 2]); }
class A_16 { 0 = 1; 1 = "x"; }
function f_16<T extends A_16>(u: T | (string | number)[]): string { const { 1: z = "d" } = u; return `${z}`; }
function form16(): string { return f_16<A_16>(new A_16()) + f_16<A_16>(["q", 2]); }
class A_17 { 0 = 1; 1 = "x"; }
function f_17<T extends A_17>(u: T | (string | number)[]): string { let z: unknown; ({ 0: z } = u); return `${z}`; }
function form17(): string { return f_17<A_17>(new A_17()) + f_17<A_17>(["q", 2]); }
class A_18 { 0 = 1; 1 = "x"; }
function f_18(u: A_18 | RegExpMatchArray): string { return `${u[0]}`; }
function form18(): string { return f_18(new A_18()) + f_18("ab".match(/a(b)/)!); }
class A_19 { 0 = 1; 1 = "x"; }
function f_19(u: A_19 | RegExpMatchArray): string { const { 0: z } = u; return `${z}`; }
function form19(): string { return f_19(new A_19()) + f_19("ab".match(/a(b)/)!); }
class A_20 { 0 = 1; 1 = "x"; }
function f_20(u: A_20 | RegExpMatchArray): string { const { 1: z = "d" } = u; return `${z}`; }
function form20(): string { return f_20(new A_20()) + f_20("ab".match(/a(b)/)!); }
class A_21 { 0 = 1; 1 = "x"; }
function f_21(u: A_21 | RegExpMatchArray): string { let z: unknown; ({ 0: z } = u); return `${z}`; }
function form21(): string { return f_21(new A_21()) + f_21("ab".match(/a(b)/)!); }
class A_22 { 0 = 1; 1 = "x"; }
function f_22<T extends A_22>(u: T | RegExpMatchArray): string { return `${u[0]}`; }
function form22(): string { return f_22<A_22>(new A_22()) + f_22<A_22>("ab".match(/a(b)/)!); }
class A_23 { 0 = 1; 1 = "x"; }
function f_23<T extends A_23>(u: T | RegExpMatchArray): string { const { 0: z } = u; return `${z}`; }
function form23(): string { return f_23<A_23>(new A_23()) + f_23<A_23>("ab".match(/a(b)/)!); }
class A_24 { 0 = 1; 1 = "x"; }
function f_24<T extends A_24>(u: T | RegExpMatchArray): string { const { 1: z = "d" } = u; return `${z}`; }
function form24(): string { return f_24<A_24>(new A_24()) + f_24<A_24>("ab".match(/a(b)/)!); }
class A_25 { 0 = 1; 1 = "x"; }
function f_25<T extends A_25>(u: T | RegExpMatchArray): string { let z: unknown; ({ 0: z } = u); return `${z}`; }
function form25(): string { return f_25<A_25>(new A_25()) + f_25<A_25>("ab".match(/a(b)/)!); }
class A_26 { 0 = 1; 1 = "x"; }
function f_26(u: A_26 | RegExpMatchArray | [number, string]): string { return `${u[0]}`; }
function form26(): string { return f_26(new A_26()) + f_26("ab".match(/a(b)/)!) + f_26([7, "t"]); }
class A_27 { 0 = 1; 1 = "x"; }
function f_27(u: A_27 | RegExpMatchArray | [number, string]): string { const { 0: z } = u; return `${z}`; }
function form27(): string { return f_27(new A_27()) + f_27("ab".match(/a(b)/)!) + f_27([7, "t"]); }
class A_28 { 0 = 1; 1 = "x"; }
function f_28(u: A_28 | RegExpMatchArray | [number, string]): string { const { 1: z = "d" } = u; return `${z}`; }
function form28(): string { return f_28(new A_28()) + f_28("ab".match(/a(b)/)!) + f_28([7, "t"]); }
class A_29 { 0 = 1; 1 = "x"; }
function f_29(u: A_29 | RegExpMatchArray | [number, string]): string { let z: unknown; ({ 0: z } = u); return `${z}`; }
function form29(): string { return f_29(new A_29()) + f_29("ab".match(/a(b)/)!) + f_29([7, "t"]); }
function f_30<T extends Set<number>>(m: Readonly<T> | Set<string>): string { const w = { m }; return `${w.m.size}`; }
function form30(): string { return f_30<Set<number>>(new Set([1, 2])) + f_30<Set<number>>(new Set(["q"])); }
function f_31<T extends Set<number>>(m: Readonly<T> | Set<string>): string { return `${m.size}`; }
function form31(): string { return f_31<Set<number>>(new Set([1, 2])) + f_31<Set<number>>(new Set(["q"])); }
function f_32<T extends Set<number>>(m: Readonly<T> | Set<string>): string { const w: { m: Readonly<T> | Set<string> } = { m }; const q = w.m; return `${q === m}`; }
function g_32<T extends { size: number }>(m: Readonly<T> | Set<string>): string { const w = { m }; return `${w.m.size}`; }
function form32(): string { return f_32<Set<number>>(new Set([1, 2])) + f_32<Set<number>>(new Set(["q"])) + g_32({ size: 5 }); }
function f_33<T extends Set<number>>(m: Readonly<T> | Set<string>): string { const w = [m]; return `${w[0]!.size}`; }
function h_33<T extends Set<number>>(m: Readonly<T> | Set<string>): string { const q = m; return `${q.size}${typeof q.has}`; }
function form33(): string { return f_33<Set<number>>(new Set([1, 2])) + h_33<Set<number>>(new Set(["q"])); }
function g_34<T extends Set<number>>(w: { m: Readonly<T> | Set<string> }): string { return `${w.m.size}`; }
function form34(): string { return g_34<Set<number>>({ m: new Set([1, 2]) }); }
function g_35<T extends Set<number>>(w: { m: T | Set<string> }): string { return `${w.m.size}`; }
function form35(): string { return g_35<Set<number>>({ m: new Set([1, 2]) }); }
function g_36<T extends Set<number>>(w: { m: Readonly<T> | Set<string> }): string { const x = w.m; return x instanceof Set ? "s" : "n"; }
function form36(): string { return g_36<Set<number>>({ m: new Set([1, 2]) }); }
function g_37<T extends Set<number>>(w: { m: Readonly<T> | Set<string> }): string { const x = w.m; return `${x.size}`; }
function form37(): string { return g_37<Set<number>>({ m: new Set([1, 2]) }); }
function g_38<T extends { a: number }>(w: { m: Readonly<T> | string[] }): string { const x = w.m; return Array.isArray(x) ? "s" : `${x.a}`; }
function form38(): string { return g_38<{ a: number }>({ m: { a: 1 } }); }
class A_39 { n = 1 }
class B_39 { n = "b" }
function g_39<T extends A_39>(w: { m: Readonly<T> | B_39 }): string { return `${w.m.n}`; }
function form39(): string { return g_39<A_39>({ m: new A_39() }) + g_39<A_39>({ m: new B_39() }); }
function g_40<T extends Map<string, number>>(w: { m: Readonly<T> | Map<string, string> }): string { return `${w.m.size}`; }
function form40(): string { return g_40<Map<string, number>>({ m: new Map([["a", 1]]) }); }
type Q_41<T> = { readonly [K in keyof T]: T[K] };
class D_41 { constructor(readonly n: number) {} twice(): number { return this.n * 2; } }
function g_41<T extends Set<number>>(w: { m: Q_41<T> | Set<string> | null }): string { let s = ""; w.m?.forEach((v: number | string) => { s += typeof v; }); return s; }
function h_41<T extends D_41>(w: Readonly<Required<T>> | Set<string> | { twice(): string }): string { return "size" in w ? `s${w.size}` : `${w.twice()}`; }
function r_41<T extends Set<number>>(o: { m: Readonly<T> | Set<string> | string[] }): string { const { m } = o; return Array.isArray(m) ? "a" : `${m.size}`; }
function k_41<T extends Set<number>, K extends "size">(m: Readonly<T> | Set<string>, k_41: K): string { return `${m[k_41]}`; }
function form41(): string {
  return [g_41<Set<number>>({ m: new Set([1, 2]) }), g_41<Set<number>>({ m: new Set(["a"]) }), g_41<Set<number>>({ m: null }),
    h_41<D_41>(new D_41(4)), h_41<D_41>(new Set(["x"])), h_41<D_41>({ twice: () => "lit" }),
    r_41<Set<number>>({ m: new Set([1]) }), r_41<Set<number>>({ m: ["x"] }),
    k_41<Set<number>, "size">(new Set([1, 2, 3]), "size")].join();
}
class Box_42<V> { constructor(readonly v: V) {} show(): string { return typeof this.v; } }
function a_42(m: Readonly<Set<number>> | Set<string>): string { let s = ""; m.forEach((v: number | string) => { s += typeof v; }); return s + m.size; }
function b_42(m: Readonly<Box_42<number>> | Box_42<string>): string { return `${m.v}`; }
function c_42(m: { x: Readonly<Box_42<number>> | Box_42<string> }): string { return m.x.show(); }
function d_42<T extends Box_42<number>>(m: { x: Readonly<T> | Box_42<string> }): string { return m.x.show() + `${m.x.v}`; }
function form42(): string { return [a_42(new Set([1])), a_42(new Set(["1"])), b_42(new Box_42(1)), b_42({ v: 4, show: () => "o" }), b_42(new Box_42("s")), c_42({ x: new Box_42(1) }), c_42({ x: new Box_42("") }), c_42({ x: { v: 1, show: () => "lit" } }), d_42<Box_42<number>>({ x: new Box_42(2) }), d_42<Box_42<number>>({ x: new Box_42("q") })].join(); }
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
    form31(),
    form32(),
    form33(),
    form34(),
    form35(),
    form36(),
    form37(),
    form38(),
    form39(),
    form40(),
    form41(),
    form42(),
  ].join("; ");
}
