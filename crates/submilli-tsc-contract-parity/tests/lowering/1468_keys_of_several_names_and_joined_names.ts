// result: 2; 2; 2; 2; 2; 0; 1,5,9; 1t9; 4t9; t; tecd; 3; a; a; objectobjectobject; tk1; 5t; gg1; 1,5,3,c|t;no; 1,5,number,215z; cp; cp; cp; cp; cp; cp; cp; cp; cp; p; a0bx; a0axa0; cundefined; 5; c; bbbbabc; yx
// A key of several names off a union of a utility of a type parameter
// (I-3147), a key joined from two surrogate halves (I-709), a defaulted
// element by a key of a literal and `number` (I-931), and a name one `case`
// clause declares, used in another (INT-460).
interface I_1 { size: number; has: number }
function f_1<T extends I_1>(m: Readonly<T> | I_1, k: "size" | "has"): number { return m[k]; }
function form1(): number { return f_1({ size: 1, has: 2 }, "has"); }
interface I_2 { size: number; has: number }
function f_2<T extends I_2>(m: Partial<T> | I_2, k: "size" | "has"): number | undefined { return m[k]; }
function form2(): number | undefined { return f_2({ size: 1, has: 2 }, "has"); }
interface I_3 { size: number; has: number }
function f_3<T extends { v: I_3 }>(m: T["v"] | I_3, k: "size" | "has"): number { return m[k]; }
function form3(): number { return f_3<{ v: I_3 }>({ size: 1, has: 2 }, "has"); }
interface I_4 { size: number; has: number }
type My_4<T> = { [K in keyof T]: T[K] };
function f_4<T extends I_4>(m: My_4<T> | I_4, k: "size" | "has"): number { return m[k]; }
function form4(): number { return f_4({ size: 1, has: 2 }, "has"); }
interface I_5 { size: number; has: number }
function f_5<T extends I_5 | undefined>(m: NonNullable<T> | I_5, k: "size" | "has"): number { return m[k]; }
function form5(): number { return f_5({ size: 1, has: 2 }, "has"); }
function form6(): number { const k = `${"\ud83d"}${"\ude00"}` as const; const o = { [k]: 1, b: 2 }; const { [k]: v } = o; return v - 1; }
function f_7(k: "a" | number): number { const { [k]: v = 9 } = { a: 1, [Number("3")]: 5 }; return v; }
function form7(): string { return `${f_7("a")},${f_7(3)},${f_7(4)}`; }
function f_8(n: number): number { switch (n) { case 0: let x = 1; return x; case 1: x = 2; return x; default: return 9; } }
function form8(): string { let s = ""; try { s += f_8(0); } catch (e) { s += "t"; } try { s += f_8(1); } catch (e) { s += "t"; } return s + f_8(2); }
function f_9(n: number): number { switch (n) { case 0: let x: number; x = 4; return x; case 1: const g = () => x; x = 3; return g(); default: return 9; } }
function form9(): string { let s = ""; try { s += f_9(0); } catch (e) { s += "t"; } try { s += f_9(1); } catch (e) { s += "t"; } return s + f_9(2); }
function f_10(n: number): string { let s = ""; for (let i = 0; i < 3; i++) { switch (i) { case 0: s += "z"; break; case 1: let y: string; y = "a"; s += y; break; case 2: y = "b"; s += y; break; } } return s; }
function form10(): string { try { return f_10(0); } catch (e) { return "t"; } }
function f_11(n: number): string { switch (n) { case 0: return k(2); case 1: function k(i: number): string { return i > 0 ? k(i - 1) + c : "e"; } const c = "c"; return k(1); default: return "d"; } }
function form11(): string { let r = ""; for (const i of [0, 1, 2]) { try { r += f_11(i); } catch (e) { r += "t"; } } return r; }
function f_12<T>(x: unknown): T { return x as T; }
function form12(): string { return `${f_12<number>(3)}`; }
function f_13<T>(x: T | number): T { return x as T; }
function form13(): string { return `${f_13<string>("a")}`; }
interface Th_14<V> { v: V }
function f_14<T>(x: T | Th_14<T>): T { const r = x; return r as T; }
function form14(): string { return `${f_14<string>("a")}`; }
interface Th_15<V> { then<U>(f_15: (v: V) => U): U }
function f_15<T>(x: Th_15<T>): string { const y = x as Th_15<T> | T; return typeof y; }
function g_15<T>(x: T): string { return typeof x; }
function h_15<T>(x: Th_15<T>): string { return g_15(x) + g_15<Th_15<T>>(x); }
function form15(): string { const t: Th_15<number> = { then<U>(f_15: (v: number) => U): U { return f_15(1); } }; return f_15(t) + h_15(t); }
function f_16(n: number): string { let r = ""; try { r += a(); } catch (e) { r += "t"; } const k = `k${n}`; r += a(); return r; function a(): string { return k; } }
function form16(): string { return f_16(1); }
function f_17(n: number): string { let r = ""; if (n > 5) { r = a(); } let k = 4; k += n; r += a(); return r; function a(): string { return `${k}`; } }
function form17(): string { let r = f_17(1); try { r += f_17(9); } catch (e) { r += "t"; } return r; }
class A_18 { m2 = () => 3; m3(): number { return 1; } get g(): string { return "g"; } }
class B_18 extends A_18 { t(): string { return super["g"] + super.g; } u(): number { return super["m3"]().valueOf(); } }
function form18(): string { const b = new B_18(); return b.t() + b.u(); }
class C_19 {
  c = 3;
  self(): this { return this; }
  m(): string {
    if (this instanceof D_19) {
      const { a: b, ...s } = this;
      return `${b},${s.t},${s.c},${Object.keys(s).join("|")}`;
    }
    return "no";
  }
}
class D_19 extends C_19 { a = 1; t = 5; }
function form19(): string { return new D_19().m() + ";" + new C_19().m(); }
class E_20 { a = 1; t = 5; self(): this { return this; } }
function rest_20<T extends E_20>(x: T): string { const { a, ...s } = x; const { self, t } = { self: 1, ...s }; return `${a},${t},${typeof self},${Object.keys(s).length}`; }
class F_20 extends E_20 { z = "z"; m(): string { const { a, ...s } = this; return `${a}${s.t}${s.z}`; } }
function form20(): string { return rest_20(new F_20()) + new F_20().m(); }
interface I_21 { 0: string; a: string }
function f_21<T extends I_21>(m: Readonly<T> | I_21, k: "a" | "0"): string { return m[k]; }
function form21(): string { return `${f_21<I_21>({ 0: "p", a: "c" }, "a") + f_21<I_21>({ 0: "p", a: "c" }, "0")}`; }
interface I_22 { 0: string; a: string }
function f_22<T extends I_22>(m: T | I_22, k: "a" | "0"): string { return m[k]; }
function form22(): string { return `${f_22<I_22>({ 0: "p", a: "c" }, "a") + f_22<I_22>({ 0: "p", a: "c" }, "0")}`; }
interface I_23 { 0: string; 1: string }
function f_23<T extends I_23>(m: T | I_23, k: 0 | 1): string { return m[k]; }
function form23(): string { return `${f_23<I_23>({ 0: "p", 1: "c" }, 1) + f_23<I_23>({ 0: "p", 1: "c" }, 0)}`; }
interface I_24 { 0: string; a: string }
function f_24<T extends { v: I_24 }>(m: T["v"] | I_24, k: "a" | "0"): string { return m[k]; }
function form24(): string { return `${f_24<{ v: I_24 }>({ 0: "p", a: "c" }, "a") + f_24<{ v: I_24 }>({ 0: "p", a: "c" }, "0")}`; }
interface I_25 { 0: string; a: string }
function f_25<T extends I_25>(m: Readonly<T> | I_25, k: "a" | "0"): string { const { [k]: v } = m; return v; }
function form25(): string { return `${f_25<I_25>({ 0: "p", a: "c" }, "a") + f_25<I_25>({ 0: "p", a: "c" }, "0")}`; }
interface I_26 { 0: string; a: string }
function f_26<T extends I_26>(m: T, k: "a" | "0"): string { return m[k]; }
function form26(): string { return `${f_26<I_26>({ 0: "p", a: "c" }, "a") + f_26<I_26>({ 0: "p", a: "c" }, "0")}`; }
interface I_27 { 0: string; a: string }
function f_27<T extends I_27>(m: Readonly<T>, k: "a" | "0"): string { return m[k]; }
function form27(): string { return `${f_27<I_27>({ 0: "p", a: "c" }, "a") + f_27<I_27>({ 0: "p", a: "c" }, "0")}`; }
interface I_28 { 0: string; a: string }
function f_28(m: { 0: string; a: string; z: 1 } | I_28, k: "a" | "0"): string { return m[k]; }
function form28(): string { return `${f_28({ 0: "p", a: "c" }, "a") + f_28({ 0: "p", a: "c" }, "0")}`; }
interface I_29 { a: string; b: string }
function f_29<T extends I_29>(m: Readonly<T> | I_29, k: "a" | "b"): string { return m[k]; }
function form29(): string { return `${f_29<I_29>({ b: "p", a: "c" }, "a") + f_29<I_29>({ b: "p", a: "c" }, "b")}`; }
interface I_30 { 0: string; a: string }
function f_30<T extends I_30>(m: T | I_30 | [string, string] & { a: string }, k: 0): string { return m[k]; }
function form30(): string { return `${f_30<I_30>({ 0: "p", a: "c" }, 0)}`; }
class A_31 { 0 = "a0"; x = "ax"; } class B { 0 = "b0"; x = "bx"; }
function f_31(m: A_31 | B, k: "x" | "0"): string { return m[k]; }
function form31(): string { return `${f_31(new A_31(), "0") + f_31(new B(), "x")}`; }
class A_32 { 0 = "a0"; x = "ax"; }
function f_32<T extends A_32>(m: Readonly<T> | A_32, k: "x" | "0" | 0): string { return m[k]; }
function form32(): string { return `${f_32<A_32>(new A_32(), "0") + f_32<A_32>(new A_32(), "x") + f_32<A_32>(new A_32(), 0)}`; }
interface I_33 { 0: string; a: string }
function f_33<T extends I_33>(m: Readonly<T> | I_33 | undefined, k: "a" | "0"): string | undefined { return m?.[k]; }
function form33(): string { return `${f_33<I_33>({ 0: "p", a: "c" }, "a") ?? ""}${f_33<I_33>(undefined, "0")}`; }
interface I_34 { 0: number; a: number }
function f_34(m: I_34, k: "a" | "0"): number { m[k]++; return m[k]; }
function form34(): string { return `${f_34({ 0: 1, a: 4 }, "a")}`; }
interface I_35 { 0: () => string; a(): string }
function f_35<T extends I_35>(m: T | I_35, k: "a" | "0"): string { return m[k](); }
function form35(): string { return `${f_35<I_35>({ 0: () => "p", a: () => "c" }, "a")}`; }
interface I_36 { 0: string; 1: string }
function f_36<T extends I_36>(m: Readonly<T> | I_36, k: 0 | 1): string { const { [k]: v } = m; return v; }
function g_36<T extends I_36>(m: T | I_36, k: "0" | "1"): string { let v = ""; ({ [k]: v } = m); let s = ""; for (const { [k]: w } of [m]) s += w; const { [k]: z = "d" } = m; return v + s + z; }
function h_36<T extends I_36>(m: Readonly<T> | I_36, k: "0" | "1"): string { const { [k]: z, ...r } = m; return z; }
function i_36<T extends I_36>(m: T | string[], k: 0 | 1): string { const { [k]: v } = m; return v; }
function form36(): string { const o = { 0: "a", 1: "b" }; return f_36<I_36>(o, 1) + g_36<I_36>(o, "1") + h_36<I_36>(o, "0") + i_36<I_36>(o, 1) + i_36<I_36>(["c", "d"], 0); }
class C_37 { 0 = "x"; 1 = "y"; }
function f_37<T extends C_37>(m: T | C_37, k: 0 | 1): string { const { [k]: v } = m; return v; }
function g_37<T extends C_37, K extends 0 | 1>(m: T | C_37, k: K): string { const { [k]: v } = m; return `${v}`; }
function form37(): string { return f_37<C_37>(new C_37(), 1) + g_37<C_37, 0>(new C_37(), 0); }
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
  ].join("; ");
}
