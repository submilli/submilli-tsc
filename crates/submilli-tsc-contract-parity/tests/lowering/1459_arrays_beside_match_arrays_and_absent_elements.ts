// result: undefined,4; 5,b; s,b; s,b; 1,b; 1,b; 1,b,d; true;1,b;1; 1,b; 1,b,2; 1,b,2; 1,b,0; 1,b; 0,1; 5,1; 0,1,4; undefined,a; d,a; undefined,4
// Arrays of other elements beside a regex match array (I-563), a pattern's
// element a default's literal lacks (I-561) and the reads of records beside
// arrays and byte arrays that I-564 names (INT-460).
function f_1(t?: [number, string]): number | undefined { const { 0: a } = t || {}; return a; }
function form1(): string { return `${f_1()},${f_1([4, "a"])}`; }
function f_2(x: number[] | RegExpMatchArray, i: number): unknown { return x[i]; }
function form2(): string { const m = "ab".match(/b/); return `${f_2([1, 5], 1)},${m === null ? "" : f_2(m, 0)}`; }
function f_3(x: (string | number)[] | RegExpMatchArray, i: number): string | number | undefined { return x[i]; }
function form3(): string { const m = "ab".match(/b/); return `${f_3([1, "s"], 1)},${m === null ? "" : f_3(m, 0)}`; }
function f_4(x: string[] | RegExpExecArray, i: number): string | undefined { return x[i]; }
function form4(): string { const m = /b/.exec("ab"); return `${f_4(["a", "s"], 1)},${m === null ? "" : f_4(m, 0)}`; }
function f_5(x: number[] | RegExpMatchArray): number | string | undefined { return x[0]; }
function form5(): string { const m = "ab".match(/b/); return `${f_5([1, 5])},${m === null ? "" : f_5(m)}`; }
function f_6(x: number[] | RegExpMatchArray): number | string | undefined { const { 0: a } = x; return a; }
function form6(): string { const m = "ab".match(/b/); return `${f_6([1, 5])},${m === null ? "" : f_6(m)}`; }
function f_7(x: number[] | RegExpMatchArray): number | string { const [a = "d"] = x; return a; }
function form7(): string { const m = "ab".match(/b/); return `${f_7([1, 5])},${m === null ? "" : f_7(m)},${f_7([])}`; }
function f_8(x: boolean[] | RegExpMatchArray): string { let s = ""; for (const e of x) { s += `${e};`; } return s + x.length; }
function form8(): string { const m = "ab".match(/b/); return `${f_8([true])},${m === null ? "" : f_8(m)}`; }
function f_9(x: [number, boolean] | RegExpMatchArray): unknown { return x[0]; }
function form9(): string { const m = "ab".match(/b/); return `${f_9([1, true])},${m === null ? "" : f_9(m)}`; }
function f_10(x: number[] | RegExpMatchArray, k: "length" | 0): number | string | undefined { return x[k]; }
function form10(): string { const m = "ab".match(/b/); return `${f_10([1, 5], 0)},${m === null ? "" : f_10(m, 0)},${f_10([1, 2], "length")}`; }
function f_11(x: string[] | RegExpMatchArray, k: "length" | 0): number | string | undefined { return x[k]; }
function form11(): string { const m = "ab".match(/b/); return `${f_11(["1", "5"], 0)},${m === null ? "" : f_11(m, 0)},${f_11(["1", "2"], "length")}`; }
function f_12(x: number[] | RegExpMatchArray | Uint8Array, i: number): number | string | undefined { return x[i]; }
function form12(): string { const m = "ab".match(/b/); return `${f_12([1, 5], 0)},${m === null ? "" : f_12(m, 0)},${f_12(new Uint8Array(3), 2)}`; }
function f_13(x: number[] | RegExpExecArray): number | string | undefined { return x?.[0]; }
function form13(): string { const m = /b/.exec("ab"); return `${f_13([1, 5])},${m === null ? "" : f_13(m)}`; }
function r_14(x: Uint8Array | { 0: number; 64: number }): number { return x[0]; }
function form14(): string { const b = new Uint8Array(2); return `${r_14(b)},${r_14({ 0: 1, 64: 2 })}`; }
function r_15(x: number[] | { 0: number; 64: number }): number { return x[0]; }
function form15(): string { return `${r_15([5])},${r_15({ 0: 1, 64: 2 })}`; }
function r_16(x: Uint8Array | { 0: number; 2: number }): number { return x[0]; }
function form16(): string { const b = new Uint8Array(2); const t: [number, number, number] = [4, 5, 6]; return `${r_16(b)},${r_16({ 0: 1, 2: 2 })},${r_16(t)}`; }
function f_17(t?: [number, string]): string | undefined { const { 1: a } = t || {}; return a; }
function form17(): string { return `${f_17()},${f_17([4, "a"])}`; }
function f_18(t?: [number, string]): string { const { 1: a = "d" } = t || {}; return a; }
function form18(): string { return `${f_18()},${f_18([4, "a"])}`; }
function f_19(t?: [number, string]): string | number | undefined { let a: number | undefined; ({ 0: a } = t || {}); return a; }
function form19(): string { return `${f_19()},${f_19([4, "a"])}`; }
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
  ].join("; ");
}
