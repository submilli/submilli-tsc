// result: R; 00; ux; u2; u2; u2; u2; 3,4; 4,3; 4; 3,number3,bigint; 4; 3,number3,bigint; nyy; nny; az; nyy; nyy; nyn; ynn; nnn; stringstringstring; nyq; 211
// A type parameter's value or a `String` beside other values in a condition
// (I-927), and the updates of one that may be `undefined` or a `bigint`
// (I-1466, INT-460).
let g0_1: number = -3; let g1_1: String = "";
function f_1<T>(a: T): string { if ((g1_1 && a) || g0_1) { return "R"; } return ""; }
function form1(): string { return f_1("u"); }
function f_2<T>(a: T, g1: String): unknown { return (g1 && a) || 0; }
function form2(): string { return `${f_2("u", "")}${f_2("", "x")}`; }
function f_3<T>(a: T, g1: String): unknown { return a || g1; }
function form3(): string { return `${f_3("u", "")}${f_3("", "x")}`; }
function f_4<T>(a: T, n: number): unknown { return a || n; }
function form4(): string { return `${f_4("u", 1)}${f_4("", 2)}`; }
function f_5<T>(a: T | String, n: number): unknown { return a || n; }
function form5(): string { return `${f_5("u", 1)}${f_5("", 2)}`; }
function f_6<T>(a: T | string, n: number): unknown { return a || n; }
function form6(): string { return `${f_6("u", 1)}${f_6("", 2)}`; }
function f_7<T>(a: T | String | undefined, n: number): unknown { return a ?? n; }
function form7(): string { return `${f_7("u", 1)}${f_7(undefined, 2)}`; }
function f_8<T extends number | undefined>(o: { v: T | number }): number { const r = o.v!++; return r; }
function form8(): string { const o: { v: number | undefined } = { v: 3 }; const q = { v: 3 }; const r = f_8(q); return `${r},${q.v}`; }
function f_9<T extends number | undefined>(xs: (T | number)[]): number { return xs[0]!--; }
function form9(): string { const xs = [4]; const r = f_9(xs); return `${r},${xs[0]}`; }
function f_10<T extends number>(o: { v: (T & { b?: 1 }) | number }): number { o.v++; return o.v; }
function form10(): number { return f_10({ v: 3 }); }
function f_11<T extends bigint | number>(o: { v: (T & {}) | number | bigint }): string { const r = o.v++; return `${r},${typeof o.v}`; }
function form11(): string { return f_11({ v: 3 }) + f_11({ v: 3n }); }
function f_12<T extends bigint>(o: { v: (T & {}) | bigint }): bigint { return ++o.v; }
function form12(): string { return `${f_12({ v: 3n })}`; }
function f_13<T extends bigint | number>(o: { v: T | number | bigint }): string { const r = o.v++; return `${r},${typeof o.v}`; }
function form13(): string { return f_13({ v: 3 }) + f_13({ v: 3n }); }
function f_14<T>(a: T, b: String): string { if (a || b) return "y"; return "n"; }
function form14(): string { return f_14(0, "") + f_14(0, "a") + f_14("z", ""); }
function f_15<T>(a: T, b: String): string { return (a ?? b) ? "y" : "n"; }
function form15(): string { return f_15(0, "") + f_15(0, "a") + f_15("z", ""); }
function f_16<T>(a: T, b: String): string { return `${a || b}`; }
function form16(): string { return f_16(0, "") + f_16(0, "a") + f_16("z", ""); }
function f_17<T>(a: T, b: String): string { const x = a || b; return x ? "y" : "n"; }
function form17(): string { return f_17(0, "") + f_17(0, "a") + f_17("z", ""); }
function f_18<T>(a: T, b: String): string { return (a || b) && "n" ? "y" : "n"; }
function form18(): string { return f_18(0, "") + f_18(0, "a") + f_18("z", ""); }
function f_19<T>(a: T, b: String): string { const x: T | String = b; return x ? "y" : "n"; }
function form19(): string { return f_19(0, "") + f_19(0, "a") + f_19("z", ""); }
function f_20<T>(a: T, b: String): string { return !(a || b) ? "y" : "n"; }
function form20(): string { return f_20(0, "") + f_20(0, "a") + f_20("z", ""); }
function f_21<T>(a: T, b: String): string { return a && b ? "y" : "n"; }
function form21(): string { return f_21(0, "") + f_21(0, "a") + f_21("z", ""); }
function f_22<T>(a: T, b: String): string { let x: T | String = a; x = b; return `${typeof x}`; }
function form22(): string { return f_22(0, "") + f_22(0, "a") + f_22("z", ""); }
function f_23<T>(a: T, b: String): string { return a ? "q" : b ? "y" : "n"; }
function form23(): string { return f_23(0, "") + f_23(0, "a") + f_23("z", ""); }
function f_24<T>(a: T, b: String): string { const x = a ? a : b; return x ? "1": "2"; }
function form24(): string { return f_24(0, "") + f_24(0, "a") + f_24("z", ""); }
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
  ].join("; ");
}
