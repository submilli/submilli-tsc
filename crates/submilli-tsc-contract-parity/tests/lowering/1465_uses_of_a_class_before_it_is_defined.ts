// result: |tttt|vvvv|xxxx; |ttttt|vvvmvSvcv; |t|vvvmvSvcv; |t|vvvmvSvcv; |t|vvvmvSvcv; |t|vvvmvSvcv; |t|vvvmvSvcv; vvv|tttt|vvv|65; |||v||||v|v||ttttttttt|vvvvSvvvvvv|0; RR
// A use of a class before it is defined throws a `ReferenceError` where
// JavaScript evaluates its name: after the right side of a write by the name
// (I-3152), before the arguments and the key of what is read off it (INT-460).
let s_1 = ""; function v_1(): string { s_1 += "v"; return "x"; }
class A_1 { static nam: string = "a"; static other: string = "o"; }
function n_1(): void { B_1.nam = v_1(); }
function o_1(): void { B_1.other = v_1(); }
function p_1(): void { B_1.own = v_1(); }
function q_1(): void { B_1.own += v_1(); }
let r_1 = "";
for (const f of [n_1, o_1, p_1, q_1]) { try { f(); r_1 += "!"; } catch (e) { r_1 += e instanceof ReferenceError ? "t" : "?"; } }
class B_1 extends A_1 { static own: string = "w"; }
const before_1 = s_1; s_1 = "";
n_1(); o_1(); p_1(); q_1();
function form1(): string { return `${before_1}|${r_1}|${s_1}|${B_1.nam}${B_1.other}${B_1.own}`; }
let s_2 = ""; function v_2(): number { s_2 += "v"; return 0; }
function p_2(): void { B_2.xs[v_2()] = v_2(); }
function q_2(): void { B_2.m(v_2()); }
function t_2(): void { B_2.set = v_2(); }
function u_2(): void { new B_2(v_2()); }
function w_2(): void { B_2.xs.push(v_2()); }
let r_2 = "";
for (const f of [p_2, q_2, t_2, u_2, w_2]) { try { f(); r_2 += "!"; } catch (e) { r_2 += e instanceof ReferenceError ? "t" : "?"; } }
class B_2 { static xs: number[] = [1]; static m(n: number): void { s_2 += "m"; } static set set(n: number) { s_2 += "S"; } constructor(n: number) { s_2 += "c"; } }
const before_2 = s_2; s_2 = "";
p_2(); q_2(); t_2(); u_2(); w_2();
function form2(): string { return `${before_2}|${r_2}|${s_2}`; }
let s_3 = ""; function v_3(): number { s_3 += "v"; return 0; }
function p_3(): void { B_3.xs[v_3()] = v_3(); }
function q_3(): void { B_3.m(v_3()); }
function t_3(): void { B_3.set = v_3(); }
function u_3(): void { new B_3(v_3()); }
function w_3(): void { B_3.xs.push(v_3()); }
let r_3 = "";
for (const f of [p_3]) { try { f(); r_3 += "!"; } catch (e) { r_3 += e instanceof ReferenceError ? "t" : "?"; } }
class B_3 { static xs: number[] = [1]; static m(n: number): void { s_3 += "m"; } static set set(n: number) { s_3 += "S"; } constructor(n: number) { s_3 += "c"; } }
const before_3 = s_3; s_3 = "";
p_3(); q_3(); t_3(); u_3(); w_3();
function form3(): string { return `${before_3}|${r_3}|${s_3}`; }
let s_4 = ""; function v_4(): number { s_4 += "v"; return 0; }
function p_4(): void { B_4.xs[v_4()] = v_4(); }
function q_4(): void { B_4.m(v_4()); }
function t_4(): void { B_4.set = v_4(); }
function u_4(): void { new B_4(v_4()); }
function w_4(): void { B_4.xs.push(v_4()); }
let r_4 = "";
for (const f of [q_4]) { try { f(); r_4 += "!"; } catch (e) { r_4 += e instanceof ReferenceError ? "t" : "?"; } }
class B_4 { static xs: number[] = [1]; static m(n: number): void { s_4 += "m"; } static set set(n: number) { s_4 += "S"; } constructor(n: number) { s_4 += "c"; } }
const before_4 = s_4; s_4 = "";
p_4(); q_4(); t_4(); u_4(); w_4();
function form4(): string { return `${before_4}|${r_4}|${s_4}`; }
let s_5 = ""; function v_5(): number { s_5 += "v"; return 0; }
function p_5(): void { B_5.xs[v_5()] = v_5(); }
function q_5(): void { B_5.m(v_5()); }
function t_5(): void { B_5.set = v_5(); }
function u_5(): void { new B_5(v_5()); }
function w_5(): void { B_5.xs.push(v_5()); }
let r_5 = "";
for (const f of [t_5]) { try { f(); r_5 += "!"; } catch (e) { r_5 += e instanceof ReferenceError ? "t" : "?"; } }
class B_5 { static xs: number[] = [1]; static m(n: number): void { s_5 += "m"; } static set set(n: number) { s_5 += "S"; } constructor(n: number) { s_5 += "c"; } }
const before_5 = s_5; s_5 = "";
p_5(); q_5(); t_5(); u_5(); w_5();
function form5(): string { return `${before_5}|${r_5}|${s_5}`; }
let s_6 = ""; function v_6(): number { s_6 += "v"; return 0; }
function p_6(): void { B_6.xs[v_6()] = v_6(); }
function q_6(): void { B_6.m(v_6()); }
function t_6(): void { B_6.set = v_6(); }
function u_6(): void { new B_6(v_6()); }
function w_6(): void { B_6.xs.push(v_6()); }
let r_6 = "";
for (const f of [u_6]) { try { f(); r_6 += "!"; } catch (e) { r_6 += e instanceof ReferenceError ? "t" : "?"; } }
class B_6 { static xs: number[] = [1]; static m(n: number): void { s_6 += "m"; } static set set(n: number) { s_6 += "S"; } constructor(n: number) { s_6 += "c"; } }
const before_6 = s_6; s_6 = "";
p_6(); q_6(); t_6(); u_6(); w_6();
function form6(): string { return `${before_6}|${r_6}|${s_6}`; }
let s_7 = ""; function v_7(): number { s_7 += "v"; return 0; }
function p_7(): void { B_7.xs[v_7()] = v_7(); }
function q_7(): void { B_7.m(v_7()); }
function t_7(): void { B_7.set = v_7(); }
function u_7(): void { new B_7(v_7()); }
function w_7(): void { B_7.xs.push(v_7()); }
let r_7 = "";
for (const f of [w_7]) { try { f(); r_7 += "!"; } catch (e) { r_7 += e instanceof ReferenceError ? "t" : "?"; } }
class B_7 { static xs: number[] = [1]; static m(n: number): void { s_7 += "m"; } static set set(n: number) { s_7 += "S"; } constructor(n: number) { s_7 += "c"; } }
const before_7 = s_7; s_7 = "";
p_7(); q_7(); t_7(); u_7(); w_7();
function form7(): string { return `${before_7}|${r_7}|${s_7}`; }
let s_8 = ""; function v_8(): number { s_8 += "v"; return 5; }
let r_8 = "";
function p_8(): void { [B_8.x, B_8.y] = [v_8(), v_8()]; }
function q_8(): void { ({ x: B_8.x } = { x: v_8() }); }
function t_8(): void { B_8.x ||= v_8(); }
function u_8(): void { B_8.x++; }
for (const f of [p_8, q_8, t_8, u_8]) { try { f(); r_8 += "!"; } catch (e) { r_8 += e instanceof ReferenceError ? "t" : "?"; } }
class B_8 { static x = 0; static y = 0; }
const before_8 = s_8; s_8 = "";
p_8(); q_8(); t_8(); u_8();
function form8(): string { return `${before_8}|${r_8}|${s_8}|${B_8.x}${B_8.y}`; }
let s_9 = ""; function v_9(): number { s_9 += "v"; return 0; }
class B0_9 { static x = 1; }
function useA_9(): void { B_9.o.x = v_9(); }
function useB_9(): void { B_9.o[`x${v_9()}`] = v_9(); }
function useC_9(): void { B_9.g = v_9(); }
function useD_9(): string { return `${v_9()}${B_9.x}`; }
function useE_9(): void { B_9.d ??= v_9(); }
function useF_9(): void { B_9.x = (v_9(), 3); }
function useG_9(): void { B_9.x -= v_9(); }
function useH_9(): void { [B_9.x] = [v_9()]; }
function useI_9(): void { for (B_9.x of [v_9()]) { } }
let r_9 = "";
for (const k of [useA_9, useB_9, useC_9, useD_9, useE_9, useF_9, useG_9, useH_9, useI_9]) { try { k(); r_9 += "!"; } catch (e) { r_9 += e instanceof ReferenceError ? "t" : "?"; } s_9 += "|"; }
class B_9 { static x = 0; static o: { [k: string]: number } = {}; static d: number | undefined = undefined; static set g(n: number) { s_9 += "S"; } static get g(): number { return 1; } }
const before_9 = s_9; s_9 = "";
useA_9(); useB_9(); useC_9(); useD_9(); useE_9(); useF_9(); useG_9(); useH_9(); useI_9();
function form9(): string { return `${before_9}|${r_9}|${s_9}|${B_9.x}`; }
const u_10: unknown = "str"; const mb_10: number | undefined = undefined as number | undefined;
function w_10(): void { D_10.x = u_10 as number; }
function w2_10(): void { D_10.x = mb_10!; }
let r_10 = ""; for (const f of [w_10, w2_10]) { try { f(); } catch (e) { r_10 += e instanceof ReferenceError ? "R" : e instanceof TypeError ? "T" : "?"; } }
class D_10 { static x = 0; }
function form10(): string { return r_10; }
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
  ].join("; ");
}
