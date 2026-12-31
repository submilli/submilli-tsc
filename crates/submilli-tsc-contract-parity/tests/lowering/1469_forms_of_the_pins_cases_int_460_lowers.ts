// result: 646xy3; a!false51345; 6; a1,2; a1,2; 4nqs; 3,3.0,b!,7number7number; bcbc; ab35q1r2; bc; bc; bccbccbcbc; q324ez; undefinedt; 48; trueundefined; undefined; t; 44; c; c; 441; 6; bc; c; bc; c; 2213-1q16; 00; 0; 79; 79; 79; undefined9xq; 79; 79; 7979; undefined9; 7979; 79undefinedundefinedundefined; true; true; 1undefined04undefined0undefinedundefinedundefinedundefined1undefined15undefined4undefinedundefinedundefined; undefined2; 121; 12; 12393; 1271dz4r
// trusts its guards: a guard stands for a package's declarations.
// The element, member, pattern and call forms of the pin's cases that the full
// lowering's audit left to INT-460.
class Foo_1<t> { t: t; foo: t; constructor(v: t) { this.t = v; this.foo = this.t; } get(): t { return this.t; } }
class Item_1<data> { data: data; constructor(d: data) { this.data = d; } getData(): data { return this.data; } }
class M_1<n> { n(): number { return 3; } k(): number { return this.n(); } }
function form1(): string { const f = new Foo_1<number>(4); f.t = 6; return `${f.t}${f.foo}${f.get()}${new Item_1("x").getData()}${new Item_1("y").data}${new M_1<string>().k()}`; }
type Original_2 = { foo: string; baz: boolean; bar: number };
type Mapped_2 = { [prop in keyof Original_2]: (arg: Original_2[prop]) => Original_2[prop] };
const sel_2 = <P extends string>(p: P): P => p;
const m_2: Mapped_2 = { foo: (arg) => arg + "!", baz: (arg) => !arg, [sel_2("bar")]: (arg) => 51345 };
function form2(): string { return `${m_2.foo("a")}${m_2.baz(true)}${m_2.bar(1)}`; }
class C_3 { private x = 3; m(): number { let x: number; ({ x } = this); return x; } k(): number { let y = 0; ({ x: y } = this); return y; } }
function form3(): number { return new C_3().m() + new C_3().k(); }
type OptionOne_4 = { kind: "one"; s: string };
type OptionTwo_4 = { kind: "two"; x: number; y: number };
type Options_4 = OptionOne_4 | OptionTwo_4;
type OptionHandlers_4 = { [K in Options_4["kind"]]: (option: Options_4 & { kind: K }) => string };
const hs_4: OptionHandlers_4 = { "one": (option) => option.s, "two": (option) => option.x + "," + option.y };
function form4(): string { return hs_4.one({ kind: "one", s: "a" }) + hs_4.two({ kind: "two", x: 1, y: 2 }); }
type OptionOne_5 = { kind: "one"; s: string };
type OptionTwo_5 = { kind: "two"; x: number; y: number };
type Options_5 = OptionOne_5 | OptionTwo_5;
type OptionHandlers_5 = { [K in Options_5["kind"]]: (option: Options_5 & { kind: K }) => string };
const hs_5: OptionHandlers_5 = { "one": (option) => option.s, "two": (option) => option.x + "," + option.y };
function h_5<K extends Options_5["kind"]>(option: Options_5 & { kind: K }): string { const kind = option.kind; const handler = hs_5[kind]; return handler(option); }
function form5(): string { return h_5({ kind: "one", s: "a" }) + h_5({ kind: "two", x: 1, y: 2 }); }
interface NumList_6 { kind: "n"; [x: number]: number }
interface StrList_6 { kind: "s"; [x: number]: string }
function foo_6<T extends NumList_6 | StrList_6>(arr: T & (NumList_6 | StrList_6)): string { const zz = arr[1]; return `${zz}${arr.kind}`; }
function form6(): string { return foo_6<NumList_6>({ kind: "n", 1: 4 }) + foo_6<StrList_6>({ kind: "s", 1: "q" }); }
type RV_7 = { type: "number"; value: number } | { type: "string"; value: string } | { type: "boolean"; value: boolean };
function f1_7(x: RV_7 & { type: "number" }): number { if (x.type === "number") { return x.value; } else { return x.value; } }
function f2_7(x: RV_7 & ({ type: "number" } | { type: "string" })): string { if (x.type === "number") { return x.value.toFixed(1); } else { return x.value + "!"; } }
function f3_7(x: RV_7 & { type: "number" }): string { const { value, type } = x; const y = { ...x }; const k: RV_7 = x; return `${value}${type}${y.value}${k.type}`; }
function form7(): string { return [f1_7({ type: "number", value: 3 }), f2_7({ type: "number", value: 3 }), f2_7({ type: "string", value: "b" }), f3_7({ type: "number", value: 7 })].join(); }
const cf1_8 = <T extends { [P in K]: string } & { cool: string }, K extends keyof T>(t: T, k: K): string => { const s: string = t[k]; return s + t.cool; };
const cf2_8 = <T extends { [P in K | "cool"]: string }, K extends keyof T>(t: T, k: K): string => { const s: string = t[k]; return s + t.cool; };
function form8(): string { const o = { cool: "c", b: "b" }; return cf1_8(o, "b") + cf2_8(o, "b"); }
type U_9 = { kind: "a"; v: number } | { kind: "b"; w: string };
function g_9<K extends "a" | "b">(o: U_9 & { kind: K }): string { return o.kind; }
function h_9<T extends { k: 1 }>(o: (T | { k: 2; z: string }) & { x: number }): number { return o.x + o.k; }
function i_9(o: { a: number } & ({ b: string } | { c: string })): string { return "b" in o ? o.b + o.a : o.c + o.a; }
function form9(): string { return g_9<"a">({ kind: "a", v: 1 }) + g_9<"b">({ kind: "b", w: "" }) + h_9({ k: 1, x: 2 }) + h_9({ k: 2, z: "", x: 3 }) + i_9({ a: 1, b: "q" }) + i_9({ a: 2, c: "r" }); }
const cf1_10 = <T extends { [P in K]: string } & { cool: string }, K extends keyof T>(t: T, k: K): string => { const s: string = t[k]; return s + t.cool; };
function form10(): string { const o = { cool: "c", b: "b" }; return cf1_10(o, "b"); }
const cf2_11 = <T extends { [P in K | "cool"]: string }, K extends keyof T>(t: T, k: K): string => { const s: string = t[k]; return s + t.cool; };
function form11(): string { const o = { cool: "c", b: "b" }; return cf2_11(o, "b"); }
const cf1_12 = <K extends string, T extends { [P in K]: string } & { cool: string }>(t: T, k: K): string => { const s: string = t[k]; const { cool } = t; return s + t.cool + cool; };
const cf3_12 = <K extends string>(t: { [P in K]: string } & { cool: string }, k: K): string => { const s: string = t[k]; const { cool } = t; return s + t.cool + cool; };
const cf4_12 = <K extends string>(t: { [P in K | "cool"]: string }, k: K): string => { const s: string = t[k]; return s + t.cool; };
const cf5_12 = <K extends string, T extends { [P in K | "cool"]: string }>(t: T, k: K): string => { const s: string = t[k]; return s + t.cool; };
function form12(): string { const o = { cool: "c", b: "b" }; return cf1_12(o, "b") + cf3_12(o, "b") + cf4_12(o, "b") + cf5_12(o, "b"); }
const a_13 = <T extends string>(T: T): T => T;
function b_13<x>(x: x): x { return x; }
function c_13<x, y>(x: x, y: y[]): number { return y.length; }
class D_13<v> { v: v; w: number = 1; constructor(v: v) { this.v = v; } }
class E_13<v> { constructor(public v: v) {} }
function f_13<k>(o: k): k { const k = o; return k; }
function form13(): string { return a_13("q") + b_13(3) + c_13(1, [2, 3]) + new D_13(4).v + new E_13("e").v + f_13("z"); }
class B_14 { m?(): number; }
class C_14 extends B_14 { t(): string { return `${super.m?.()}`; } u(): number { return super.m!(); } }
function form14(): string { let r = ""; try { new C_14().u(); } catch (e) { r = "t"; } return new C_14().t() + r; }
class B_15 { m?(): number; }
class M_15 extends B_15 { m(): number { return 4; } }
class C_15 extends M_15 { t(): string { return `${super.m()}`; } }
class D_15 extends B_15 { m(): number { return super.m ? super.m() : 8; } }
function form15(): string { return new C_15().t() + new D_15().m(); }
abstract class B_16 { m?(): number; }
class C_16 extends B_16 { t(): boolean { return super.m === undefined; } v(): string { const f = super.m; return typeof f; } }
function form16(): string { return `${new C_16().t()}${new C_16().v()}`; }
class B_17 { m?(): number; }
class C_17 extends B_17 { t(): string { return `${super.m?.()}`; } }
function form17(): string { return new C_17().t(); }
class B_18 { m?(): number; }
class C_18 extends B_18 { u(): number { return super.m!(); } }
function form18(): string { let r = ""; try { new C_18().u(); } catch (e) { r = "t"; } return r; }
class B_19 { get m(): (() => number) | undefined { return () => 4; } }
class C_19 extends B_19 { t(): string { return `${super.m?.()}${super.m!()}`; } }
function form19(): string { return new C_19().t(); }
const cf4_20 = <K extends string>(t: { [P in K | "cool"]: string }, k: K): string => { return t.cool; };
function form20(): string { const o = { cool: "c", b: "b" }; return cf4_20(o, "b"); }
const cf5_21 = <K extends string, T extends { [P in K | "cool"]: string }>(t: T, k: K): string => { return t.cool; };
function form21(): string { const o = { cool: "c", b: "b" }; return cf5_21(o, "b"); }
const cf4_22 = <K extends string>(t: { [P in K | "cool"]?: number }, k: K): string => { const { cool } = t; t.cool = 4; return `${t.cool}${t["cool"]}${cool}`; };
function form22(): string { const o: { cool?: number; b?: number } = { cool: 1, b: 2 }; return cf4_22<"b">(o, "b"); }
type R_23<K extends string> = Record<K | "id", number>;
function g_23<K extends string>(r: R_23<K>, k: K): number { return r.id + r[k]; }
function form23(): number { return g_23({ id: 1, z: 5 }, "z"); }
const cf1_24 = <K extends string, T extends { [P in K]: string } & { cool: string }>(t: T, k: K): string => { const s: string = t[k]; return s + t.cool; };
function form24(): string { const o = { cool: "c", b: "b" }; return cf1_24(o, "b"); }
const cf1_25 = <K extends string, T extends { [P in K]: string } & { cool: string }>(t: T, k: K): string => { const { cool } = t; return cool; };
function form25(): string { const o = { cool: "c", b: "b" }; return cf1_25(o, "b"); }
const cf3_26 = <K extends string>(t: { [P in K]: string } & { cool: string }, k: K): string => { const s: string = t[k];  return s + t.cool ; };
function form26(): string { const o = { cool: "c", b: "b" }; return cf3_26(o, "b"); }
const cf3_27 = <K extends string>(t: { [P in K]: string } & { cool: string }, k: K): string => { const { cool } = t; return cool; };
function form27(): string { const o = { cool: "c", b: "b" }; return cf3_27(o, "b"); }
function a_28<K extends string, T extends { [P in K | "n"]: number }>(t: T, k: K): string { t.n; const u = t; return `${u.n + t.n}${t[k]}${t["n"]}`; }
function b_28<U extends { v: number; w: string }, T extends Partial<U>>(t: T): string { return `${t.v ?? 0}${t.w ?? "-"}`; }
function c_28<U extends { v: number; w: string }, T extends Readonly<U>>(t: T): string { const { v } = t; return `${t.v}${t.w}${v}`; }
function d_28<K extends string, T extends Record<K | "f", () => number>>(t: T): number { return t.f(); }
function form28(): string { return a_28({ n: 1, z: 2 }, "z") + b_28({ v: 3 }) + c_28({ v: 1, w: "q" }) + d_28({ f: () => 6 }); }
function form29(): string { let n = 0; for (const { a: x } of []) { n++; } for (let { a } of []) { n++; } let a = 0; let b = ""; for ({ a: a = 1, b: b = "" } of []) { n++; } for (const { a: x = 1 } of []) { n++; } for (const { a: { b: c } } of []) { n++; } for (const {} of []) { n++; } return `${n}${a}${b}`; }
function form30(): string { let n = 0; for (const { a: x } of []) { const y = x; n++; } for (const x of []) { const y = x; n++; } for (const [x] of [] as number[][]) { n++; } return `${n}`; }
function dv_31(): number { return 7; }
function f_31(read: () => number = () => value, value = dv_31()): number { return read(); }
function form31(): string { return `${f_31()}${f_31(undefined, 9)}`; }
function dv_32(): number { return 7; }
function f_32(value: number | undefined = dv_32(), read: () => number = () => value): number { return read(); }
function form32(): string { return `${f_32()}${f_32(9)}`; }
function f_33(read: () => number = () => value, value = 7): number { return read(); }
function form33(): string { return `${f_33()}${f_33(undefined, 9)}`; }
function ov_34(): number | undefined { return undefined; }
function f_34(read: () => number | undefined = () => value, value = ov_34()): string { return `${read()}`; }
function g_34(read: () => string = () => value, value: string = "x"): string { return `${read()}`; }
function form34(): string { return `${f_34()}${f_34(undefined, 9)}${g_34()}${g_34(undefined, "q")}`; }
const f_35: (read?: () => number, value?: number) => number = (read = () => value, value = 7) => read();
function form35(): string { return `${f_35()}${f_35(undefined, 9)}`; }
function dv_36(): number { return 7; }
const f_36: (read?: () => number, value?: number) => number = function(read = () => value, value = dv_36()) { return read(); };
function form36(): string { return `${f_36()}${f_36(undefined, 9)}`; }
function dv_37(): number { return 7; }
const f_37 = (read: () => number = () => value, value: number | undefined = dv_37()): number => read();
function g_37(read: () => number = () => value, value: number | undefined = dv_37()): number { return read(); }
function form37(): string { return `${f_37()}${f_37(undefined, 9)}${g_37()}${g_37(undefined, 9)}`; }
function ov_38(): number | undefined { return undefined; }
const f_38: (read?: () => number | undefined, value?: number) => number | undefined = function(read = () => value, value = ov_38()) { return read(); };
function form38(): string { return `${f_38()}${f_38(undefined, 9)}`; }
const f_39: (value?: number) => () => number = (value = 7) => () => value;
function g_39(value: number | undefined = 7): () => number { return () => value; }
function form39(): string { return `${f_39()()}${f_39(9)()}${g_39()()}${g_39(9)()}`; }
const nd_40: (read?: () => number, value?: number) => number = (read = () => value, value = (function(iv: number | undefined = 7): number { function inner(): number { return iv; } return inner(); })()) => read();
function h_40(read: () => number | undefined = () => value, value: number | undefined = 7): number | undefined { value = undefined; return read(); }
const k_40: (read?: () => number | undefined, write?: () => void, value?: number) => number | undefined = (read = () => value, write = () => { value = undefined; }, value = 7) => { write(); return read(); };
function form40(): string { return `${nd_40()}${nd_40(undefined, 9)}${h_40()}${h_40(undefined, 9)}${k_40()}`; }
class Box_41<T> { put(a: number, b: T): boolean { return b === undefined; } }
function form41(): string { return `${new Box_41<void>().put(2)}`; }
class D_42<X> { settled: boolean = false; constructor(ex: (resolve: (value: X) => void) => void) { ex((_v: X) => { this.settled = true; }); } }
function form42(): string { return `${new D_42<void>(resolve => resolve()).settled}`; }
class Box_43<T> { v?: T; put(a: number, b: T, ...r: number[]): string { return `${a}${b}${r.length}`; } two(a: T, b: T): string { return `${a}${b}`; } }
interface I_43<T> { m(a: number, x: T): string }
function mk_43<T>(): I_43<T> { return { m(a: number, x: T): string { return `${a}${x}`; } }; }
function form43(): string { const b = new Box_43<void>(); const t: [number] = [4]; const w = (b as Box_43<void>).two(); return `${b.put(1)}${b.put(...t)}${b.two()}${b.two(undefined)}${b.put(1, undefined, 3)}${mk_43<void>().m(5)}${mk_43<void>().m(...t)}${w}`; }
interface S_44<T> { set(v: T): void; get(): T | undefined }
class Sig_44<T> implements S_44<T> { x: T | undefined = undefined; n = 0; set(v: T): void { this.x = v; this.n += arguments__44(v); } get(): T | undefined { return this.x; } }
function arguments__44(v: unknown): number { return v === undefined ? 1 : 2; }
class Sub_44 extends Sig_44<void> { go(): string { this.set(); super.set(); return `${this.n}`; } }
function form44(): string { const s: S_44<void> = new Sig_44<void>(); s.set(); const o = s as S_44<void> | undefined; o?.set(); const u: Sig_44<void> | S_44<void> = s; u.set(); return `${s.get()}${new Sub_44().go()}`; }
interface J_45 extends Array<number> { k?: number }
function f_45(x: J_45): string { const [a, b, ...r] = x; return `${a}${b}${r.length}`; }
function form45(): string { const j: J_45 = [1, 2, 3]; return f_45(j); }
interface J_46 extends Array<number> { k?: number }
function f_46(x: J_46): string { const [a = 5, ...r] = x; return `${a}${r.length}`; }
function form46(): string { const j: J_46 = [1, 2, 3]; return f_46(j); }
interface J_47 extends Array<number> { k?: number }
function f_47(x: J_47): string { const y: number[] = x; const [a = 4, b, c, d = 9] = y; return `${a}${b}${c}${d}${y.length}`; }
function form47(): string { const j: J_47 = [1, 2, 3]; return f_47(j); }
interface J_48 extends Array<number> { k?: number }
interface P_48 extends Array<{ v?: string }> { k?: number }
type T2_48 = [number, string]; interface Q_48 extends T2_48 { k?: number }
let hits_48 = 0;
function g_48(): number { hits_48 += 1; return 7; }
function f_48(x: J_48): string { let a = 0; let b = 0; const o = { m: 0 }; [a = g_48(), b, o.m, , o.m = g_48()] = x; return `${a}${b}${o.m}${hits_48}`; }
function h_48(x: P_48): string { const [{ v = "d" } = { v: "e" }, { v: w = "q" } = { v: "z" }] = x; return v + w; }
function q_48(x: Q_48): string { const [a = 5, b = "x"] = x; return `${a}${b}`; }
function form48(): string { const j: J_48 = [1, 2, 3]; const e: J_48 = []; const p: P_48 = [{}]; const t: Q_48 = [4, "r"]; return f_48(j) + h_48(p) + q_48(t); }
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
    form43(),
    form44(),
    form45(),
    form46(),
    form47(),
    form48(),
  ].join("; ");
}
