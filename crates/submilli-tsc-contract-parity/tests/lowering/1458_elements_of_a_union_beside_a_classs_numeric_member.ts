// result: 1,7; 1,7; 3; 1,7,8; 1,7,8; 1,7,2; x,a; x,a,undefined; x,a,d; 1,7,undefined; 3; 11; 3; 3; 3; ta; 152; 3undefined1; 3undefined1; 3; 4undefined1; 3undefined; 3undefined1; 31; 3undefined1undefined; 3.0undefined1.0; undefined; 4undefined1
// A numeric name of a union of a class's instance and arrays, tuples or
// objects, read by what the value is (I-512), and a class's numeric method
// called beside a function an array holds (I-515, INT-460).
class A_1 { 0 = 1; }
function f_1(u: A_1 | [number]): number { return u[0]; }
function form1(): string { return `${f_1(new A_1())},${f_1([7])}`; }
class A_2 { 0 = 1; }
function f_2(u: A_2 | [number]): number { const { 0: z } = u; return z; }
function form2(): string { return `${f_2(new A_2())},${f_2([7])}`; }
class A_3 { 0(): number { return 1; } }
function f_3(u: A_3 | (() => number)[]): number { return u[0](); }
function form3(): number { return f_3(new A_3()) + f_3([() => 2]); }
class A_4 { 0 = 1; }
function f_4(u: A_4 | number[] | { 0: number }): number { return u[0]; }
function form4(): string { return `${f_4(new A_4())},${f_4([7])},${f_4({ 0: 8 })}`; }
class A_5 { 0 = 1; }
function f_5(u: A_5 | [number] | { 0: number }): number { return u[0]; }
function form5(): string { return `${f_5(new A_5())},${f_5([7])},${f_5({ 0: 8 })}`; }
class A_6 { 0 = 1; }
class B_6 { 0 = 2; }
function f_6(u: A_6 | [number, string] | B_6): number { return u[0]; }
function form6(): string { return `${f_6(new A_6())},${f_6([7, "a"])},${f_6(new B_6())}`; }
class A_7 { 1 = "x"; }
function f_7(u: A_7 | [number, string]): string { return u["1"]; }
function form7(): string { return `${f_7(new A_7())},${f_7([7, "a"])}`; }
class A_8 { 1 = "x"; }
function f_8(u: A_8 | [number, string?]): string | undefined { return u[1]; }
function form8(): string { return `${f_8(new A_8())},${f_8([7, "a"])},${f_8([7])}`; }
class A_9 { 1: string | undefined = "x"; }
function f_9(u: A_9 | [number, string?]): string { const { 1: z = "d" } = u; return z; }
function form9(): string { return `${f_9(new A_9())},${f_9([7, "a"])},${f_9([7])}`; }
class A_10 { 0 = 1; }
function f_10(u: A_10 | [number] | undefined): number | undefined { return u?.[0]; }
function form10(): string { return `${f_10(new A_10())},${f_10([7])},${f_10(undefined)}`; }
class A_11 { 0(): number { return 1; } }
function f_11(u: A_11 | { 0(): number }): number { return u[0](); }
function form11(): number { return f_11(new A_11()) + f_11({ 0() { return 2; } }); }
class A_12 { 0(x: number): number { return x; } }
class B_12 { 0(x: number): number { return x + 1; } }
function f_12(u: A_12 | B_12): number { return u[0](5); }
function form12(): number { return f_12(new A_12()) + f_12(new B_12()); }
class A_13 { 0(): number { return 1; } }
function f_13(u: A_13 | [() => number]): number { return u[0](); }
function form13(): number { return f_13(new A_13()) + f_13([() => 2]); }
class A_14 { 0(): number { return 1; } }
function f_14(u: A_14 | (() => number)[], k: 0): number { return u[k](); }
function form14(): number { return f_14(new A_14(), 0) + f_14([() => 2], 0); }
class A_15 { 0(): number { return 1; } }
function f_15(u: A_15 | (() => number)[]): number { return u[0]!(); }
function form15(): number { return f_15(new A_15()) + f_15([() => 2]); }
class A_16 { 0(): number { return 1; } }
let s_16 = "";
function a_16(): number { s_16 += "a"; return 1; }
function f_16(u: A_16 | ((x: number) => number)[]): number { return u[0](a_16()); }
function form16(): string { let r = ""; try { r += f_16([]); } catch (e) { r += "t"; } return r + s_16; }
class A_17 { 0(): number { return 1; } }
class B_17 { 0 = (): number => 5; }
function f_17(u: A_17 | B_17 | [() => number, string]): number { return u[0](); }
function form17(): string { return `${f_17(new A_17())}${f_17(new B_17())}${f_17([() => 2, "x"])}`; }
class A_18 { 0(): number { return 3; } m(): number { return 4; } }
function g_18(u: A_18 | ((() => number) | undefined)[]): number | undefined { return u[0]?.(); }
function form18(): string { return `${g_18(new A_18())}${g_18([undefined])}${g_18([() => 1])}`; }
class A_19 { 0(): number { return 3; } m(): number { return 4; } }
function g_19(u: A_19 | { 0?: () => number }): number | undefined { return u[0]?.(); }
function form19(): string { return `${g_19(new A_19())}${g_19({})}${g_19({ 0: () => 1 })}`; }
class A_20 { 0(): number { return 3; } m(): number { return 4; } }
function g_20(u: A_20): number | undefined { return u[0]?.(); }
function form20(): string { return `${g_20(new A_20())}`; }
class A_21 { 0(): number { return 3; } m(): number { return 4; } }
function g_21(u: A_21 | { m?: () => number }): number | undefined { return u.m?.(); }
function form21(): string { return `${g_21(new A_21())}${g_21({})}${g_21({ m: () => 1 })}`; }
class A_22 { 0(): number { return 3; } m(): number { return 4; } }
class B_22 { m?(): number; 0?: () => number; }
function g_22(u: A_22 | B_22): number | undefined { return u[0]?.(); }
function form22(): string { return `${g_22(new A_22())}${g_22(new B_22())}`; }
class A_23 { 0(): number { return 3; } m(): number { return 4; } }
function g_23(u: A_23 | [(() => number) | undefined]): number | undefined { return u[0]?.(); }
function form23(): string { return `${g_23(new A_23())}${g_23([undefined])}${g_23([() => 1])}`; }
class A_24 { 0(): number { return 3; } m(): number { return 4; } }
function g_24(u: A_24 | (() => number)[]): number | undefined { return u[0]?.(); }
function form24(): string { return `${g_24(new A_24())}${g_24([() => 1])}`; }
class A_25 { 0(): number { return 3; } m(): number { return 4; } }
function g_25(u: A_25 | ((() => number) | undefined)[] | undefined): number | undefined { return u?.[0]?.(); }
function form25(): string { return `${g_25(new A_25())}${g_25([undefined])}${g_25([() => 1])}${g_25(undefined)}`; }
class A_26 { 0(): number { return 3; } m(): number { return 4; } }
function g_26(u: A_26 | ((() => number) | undefined)[]): string { return `${u[0]?.().toFixed(1)}`; }
function form26(): string { return `${g_26(new A_26())}${g_26([undefined])}${g_26([() => 1])}`; }
class A_27 { 0(): number { return 3; } m(): number { return 4; } }
function g_27(u: A_27 | (() => number)[]): number | undefined { return u[0]?.(); }
function form27(): string { return `${g_27([])}`; }
class A_28 { 0(): number { return 3; } m(): number { return 4; } }
function g_28(u: { 0(): number } | (() => number)[]): number | undefined { return u[0]?.(); }
function h_28(u: A_28 | { m: () => number }): number | undefined { return u.m?.(); }
function i_28(u: (() => number)[]): number | undefined { return u[0]?.(); }
function form28(): string { return `${h_28(new A_28())}${i_28([])}${i_28([() => 1])}`; }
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
  ].join("; ");
}
