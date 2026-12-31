// result: 21; 21; 21; 21; 21; 21; 28; 28; 28; 28; 28; 28; 26; 26; 26; 26; 26; 26; 21; 21; 21; 21; 21; 21; 11; 11; 11; 11; 11; 11; 18; 18; 18; 18; 18; 18; 16; 16; 16; 16; 16; 16; 11; 11; 11; 11; 11; 11; 11; 11; 11; 11; 11; 11; 18; 18; 18; 18; 18; 18; 16; 16; 16; 16; 16; 16; 11; 11; 11; 11; 11; 11; 18; 18; 18; 18; 18; 18; 16; 16; 16; 16; 16; 16; 11; 11; 11; 11; 11; 11
// Each generic form over a class's instance (the type parameter, `T & {}`,
// `NonNullable<T>`, `NoInfer<T>`, `O["s"]` and more) beside each kind of
// other value, its `size` read by what the value is (I-598, INT-460).
class C_1 { n = 1; get size(): number { return this.n; } }
class D_1 { size = 8; }
interface M_1 extends Map<string, number> { tag: string }
// Set<number> [Set<number>] | Set<string>
function f_1(m: Set<number> | Set<string>): string { return `${m.size}`; }
function form1(): string { return f_1(new Set([1, 2])) + f_1(new Set(["q"])); }
class C_2 { n = 1; get size(): number { return this.n; } }
class D_2 { size = 8; }
interface M_2 extends Map<string, number> { tag: string }
// T [Set<number>] | Set<string>
function f_2<T extends Set<number>>(m: T | Set<string>): string { return `${m.size}`; }
function form2(): string { return f_2<Set<number>>(new Set([1, 2])) + f_2<Set<number>>(new Set(["q"])); }
class C_3 { n = 1; get size(): number { return this.n; } }
class D_3 { size = 8; }
interface M_3 extends Map<string, number> { tag: string }
// (T & {}) [Set<number>] | Set<string>
function f_3<T extends Set<number>>(m: (T & {}) | Set<string>): string { return `${m.size}`; }
function form3(): string { return f_3<Set<number>>(new Set([1, 2])) + f_3<Set<number>>(new Set(["q"])); }
class C_4 { n = 1; get size(): number { return this.n; } }
class D_4 { size = 8; }
interface M_4 extends Map<string, number> { tag: string }
// NoInfer<T> [Set<number>] | Set<string>
function f_4<T extends Set<number>>(m: NoInfer<T> | Set<string>): string { return `${m.size}`; }
function form4(): string { return f_4<Set<number>>(new Set([1, 2])) + f_4<Set<number>>(new Set(["q"])); }
class C_5 { n = 1; get size(): number { return this.n; } }
class D_5 { size = 8; }
interface M_5 extends Map<string, number> { tag: string }
// O["s"] [Set<number>] | Set<string>
function f_5<O extends { s: Set<number> }>(m: O["s"] | Set<string>): string { return `${m.size}`; }
function form5(): string { return f_5<{ s: Set<number> }>(new Set([1, 2])) + f_5<{ s: Set<number> }>(new Set(["q"])); }
class C_6 { n = 1; get size(): number { return this.n; } }
class D_6 { size = 8; }
interface M_6 extends Map<string, number> { tag: string }
// Readonly<T> [Set<number>] | Set<string>
function f_6<T extends Set<number>>(m: Readonly<T> | Set<string>): string { return `${m.size}`; }
function form6(): string { return f_6<Set<number>>(new Set([1, 2])) + f_6<Set<number>>(new Set(["q"])); }
class C_7 { n = 1; get size(): number { return this.n; } }
class D_7 { size = 8; }
interface M_7 extends Map<string, number> { tag: string }
// Set<number> [Set<number>] | D_7
function f_7(m: Set<number> | D_7): string { return `${m.size}`; }
function form7(): string { return f_7(new Set([1, 2])) + f_7(new D_7()); }
class C_8 { n = 1; get size(): number { return this.n; } }
class D_8 { size = 8; }
interface M_8 extends Map<string, number> { tag: string }
// T [Set<number>] | D_8
function f_8<T extends Set<number>>(m: T | D_8): string { return `${m.size}`; }
function form8(): string { return f_8<Set<number>>(new Set([1, 2])) + f_8<Set<number>>(new D_8()); }
class C_9 { n = 1; get size(): number { return this.n; } }
class D_9 { size = 8; }
interface M_9 extends Map<string, number> { tag: string }
// (T & {}) [Set<number>] | D_9
function f_9<T extends Set<number>>(m: (T & {}) | D_9): string { return `${m.size}`; }
function form9(): string { return f_9<Set<number>>(new Set([1, 2])) + f_9<Set<number>>(new D_9()); }
class C_10 { n = 1; get size(): number { return this.n; } }
class D_10 { size = 8; }
interface M_10 extends Map<string, number> { tag: string }
// NoInfer<T> [Set<number>] | D_10
function f_10<T extends Set<number>>(m: NoInfer<T> | D_10): string { return `${m.size}`; }
function form10(): string { return f_10<Set<number>>(new Set([1, 2])) + f_10<Set<number>>(new D_10()); }
class C_11 { n = 1; get size(): number { return this.n; } }
class D_11 { size = 8; }
interface M_11 extends Map<string, number> { tag: string }
// O["s"] [Set<number>] | D_11
function f_11<O extends { s: Set<number> }>(m: O["s"] | D_11): string { return `${m.size}`; }
function form11(): string { return f_11<{ s: Set<number> }>(new Set([1, 2])) + f_11<{ s: Set<number> }>(new D_11()); }
class C_12 { n = 1; get size(): number { return this.n; } }
class D_12 { size = 8; }
interface M_12 extends Map<string, number> { tag: string }
// Readonly<T> [Set<number>] | D_12
function f_12<T extends Set<number>>(m: Readonly<T> | D_12): string { return `${m.size}`; }
function form12(): string { return f_12<Set<number>>(new Set([1, 2])) + f_12<Set<number>>(new D_12()); }
class C_13 { n = 1; get size(): number { return this.n; } }
class D_13 { size = 8; }
interface M_13 extends Map<string, number> { tag: string }
// Set<number> [Set<number>] | { size: number }
function f_13(m: Set<number> | { size: number }): string { return `${m.size}`; }
function form13(): string { return f_13(new Set([1, 2])) + f_13({ size: 6 }); }
class C_14 { n = 1; get size(): number { return this.n; } }
class D_14 { size = 8; }
interface M_14 extends Map<string, number> { tag: string }
// T [Set<number>] | { size: number }
function f_14<T extends Set<number>>(m: T | { size: number }): string { return `${m.size}`; }
function form14(): string { return f_14<Set<number>>(new Set([1, 2])) + f_14<Set<number>>({ size: 6 }); }
class C_15 { n = 1; get size(): number { return this.n; } }
class D_15 { size = 8; }
interface M_15 extends Map<string, number> { tag: string }
// (T & {}) [Set<number>] | { size: number }
function f_15<T extends Set<number>>(m: (T & {}) | { size: number }): string { return `${m.size}`; }
function form15(): string { return f_15<Set<number>>(new Set([1, 2])) + f_15<Set<number>>({ size: 6 }); }
class C_16 { n = 1; get size(): number { return this.n; } }
class D_16 { size = 8; }
interface M_16 extends Map<string, number> { tag: string }
// NoInfer<T> [Set<number>] | { size: number }
function f_16<T extends Set<number>>(m: NoInfer<T> | { size: number }): string { return `${m.size}`; }
function form16(): string { return f_16<Set<number>>(new Set([1, 2])) + f_16<Set<number>>({ size: 6 }); }
class C_17 { n = 1; get size(): number { return this.n; } }
class D_17 { size = 8; }
interface M_17 extends Map<string, number> { tag: string }
// O["s"] [Set<number>] | { size: number }
function f_17<O extends { s: Set<number> }>(m: O["s"] | { size: number }): string { return `${m.size}`; }
function form17(): string { return f_17<{ s: Set<number> }>(new Set([1, 2])) + f_17<{ s: Set<number> }>({ size: 6 }); }
class C_18 { n = 1; get size(): number { return this.n; } }
class D_18 { size = 8; }
interface M_18 extends Map<string, number> { tag: string }
// Readonly<T> [Set<number>] | { size: number }
function f_18<T extends Set<number>>(m: Readonly<T> | { size: number }): string { return `${m.size}`; }
function form18(): string { return f_18<Set<number>>(new Set([1, 2])) + f_18<Set<number>>({ size: 6 }); }
class C_19 { n = 1; get size(): number { return this.n; } }
class D_19 { size = 8; }
interface M_19 extends Map<string, number> { tag: string }
// Set<number> [Set<number>] | C_19
function f_19(m: Set<number> | C_19): string { return `${m.size}`; }
function form19(): string { return f_19(new Set([1, 2])) + f_19(new C_19()); }
class C_20 { n = 1; get size(): number { return this.n; } }
class D_20 { size = 8; }
interface M_20 extends Map<string, number> { tag: string }
// T [Set<number>] | C_20
function f_20<T extends Set<number>>(m: T | C_20): string { return `${m.size}`; }
function form20(): string { return f_20<Set<number>>(new Set([1, 2])) + f_20<Set<number>>(new C_20()); }
class C_21 { n = 1; get size(): number { return this.n; } }
class D_21 { size = 8; }
interface M_21 extends Map<string, number> { tag: string }
// (T & {}) [Set<number>] | C_21
function f_21<T extends Set<number>>(m: (T & {}) | C_21): string { return `${m.size}`; }
function form21(): string { return f_21<Set<number>>(new Set([1, 2])) + f_21<Set<number>>(new C_21()); }
class C_22 { n = 1; get size(): number { return this.n; } }
class D_22 { size = 8; }
interface M_22 extends Map<string, number> { tag: string }
// NoInfer<T> [Set<number>] | C_22
function f_22<T extends Set<number>>(m: NoInfer<T> | C_22): string { return `${m.size}`; }
function form22(): string { return f_22<Set<number>>(new Set([1, 2])) + f_22<Set<number>>(new C_22()); }
class C_23 { n = 1; get size(): number { return this.n; } }
class D_23 { size = 8; }
interface M_23 extends Map<string, number> { tag: string }
// O["s"] [Set<number>] | C_23
function f_23<O extends { s: Set<number> }>(m: O["s"] | C_23): string { return `${m.size}`; }
function form23(): string { return f_23<{ s: Set<number> }>(new Set([1, 2])) + f_23<{ s: Set<number> }>(new C_23()); }
class C_24 { n = 1; get size(): number { return this.n; } }
class D_24 { size = 8; }
interface M_24 extends Map<string, number> { tag: string }
// Readonly<T> [Set<number>] | C_24
function f_24<T extends Set<number>>(m: Readonly<T> | C_24): string { return `${m.size}`; }
function form24(): string { return f_24<Set<number>>(new Set([1, 2])) + f_24<Set<number>>(new C_24()); }
class C_25 { n = 1; get size(): number { return this.n; } }
class D_25 { size = 8; }
interface M_25 extends Map<string, number> { tag: string }
// Map<string, number> [Map<string, number>] | Set<string>
function f_25(m: Map<string, number> | Set<string>): string { return `${m.size}`; }
function form25(): string { return f_25(new Map([["a", 1]])) + f_25(new Set(["q"])); }
class C_26 { n = 1; get size(): number { return this.n; } }
class D_26 { size = 8; }
interface M_26 extends Map<string, number> { tag: string }
// T [Map<string, number>] | Set<string>
function f_26<T extends Map<string, number>>(m: T | Set<string>): string { return `${m.size}`; }
function form26(): string { return f_26<Map<string, number>>(new Map([["a", 1]])) + f_26<Map<string, number>>(new Set(["q"])); }
class C_27 { n = 1; get size(): number { return this.n; } }
class D_27 { size = 8; }
interface M_27 extends Map<string, number> { tag: string }
// (T & {}) [Map<string, number>] | Set<string>
function f_27<T extends Map<string, number>>(m: (T & {}) | Set<string>): string { return `${m.size}`; }
function form27(): string { return f_27<Map<string, number>>(new Map([["a", 1]])) + f_27<Map<string, number>>(new Set(["q"])); }
class C_28 { n = 1; get size(): number { return this.n; } }
class D_28 { size = 8; }
interface M_28 extends Map<string, number> { tag: string }
// NoInfer<T> [Map<string, number>] | Set<string>
function f_28<T extends Map<string, number>>(m: NoInfer<T> | Set<string>): string { return `${m.size}`; }
function form28(): string { return f_28<Map<string, number>>(new Map([["a", 1]])) + f_28<Map<string, number>>(new Set(["q"])); }
class C_29 { n = 1; get size(): number { return this.n; } }
class D_29 { size = 8; }
interface M_29 extends Map<string, number> { tag: string }
// O["s"] [Map<string, number>] | Set<string>
function f_29<O extends { s: Map<string, number> }>(m: O["s"] | Set<string>): string { return `${m.size}`; }
function form29(): string { return f_29<{ s: Map<string, number> }>(new Map([["a", 1]])) + f_29<{ s: Map<string, number> }>(new Set(["q"])); }
class C_30 { n = 1; get size(): number { return this.n; } }
class D_30 { size = 8; }
interface M_30 extends Map<string, number> { tag: string }
// Readonly<T> [Map<string, number>] | Set<string>
function f_30<T extends Map<string, number>>(m: Readonly<T> | Set<string>): string { return `${m.size}`; }
function form30(): string { return f_30<Map<string, number>>(new Map([["a", 1]])) + f_30<Map<string, number>>(new Set(["q"])); }
class C_31 { n = 1; get size(): number { return this.n; } }
class D_31 { size = 8; }
interface M_31 extends Map<string, number> { tag: string }
// Map<string, number> [Map<string, number>] | D_31
function f_31(m: Map<string, number> | D_31): string { return `${m.size}`; }
function form31(): string { return f_31(new Map([["a", 1]])) + f_31(new D_31()); }
class C_32 { n = 1; get size(): number { return this.n; } }
class D_32 { size = 8; }
interface M_32 extends Map<string, number> { tag: string }
// T [Map<string, number>] | D_32
function f_32<T extends Map<string, number>>(m: T | D_32): string { return `${m.size}`; }
function form32(): string { return f_32<Map<string, number>>(new Map([["a", 1]])) + f_32<Map<string, number>>(new D_32()); }
class C_33 { n = 1; get size(): number { return this.n; } }
class D_33 { size = 8; }
interface M_33 extends Map<string, number> { tag: string }
// (T & {}) [Map<string, number>] | D_33
function f_33<T extends Map<string, number>>(m: (T & {}) | D_33): string { return `${m.size}`; }
function form33(): string { return f_33<Map<string, number>>(new Map([["a", 1]])) + f_33<Map<string, number>>(new D_33()); }
class C_34 { n = 1; get size(): number { return this.n; } }
class D_34 { size = 8; }
interface M_34 extends Map<string, number> { tag: string }
// NoInfer<T> [Map<string, number>] | D_34
function f_34<T extends Map<string, number>>(m: NoInfer<T> | D_34): string { return `${m.size}`; }
function form34(): string { return f_34<Map<string, number>>(new Map([["a", 1]])) + f_34<Map<string, number>>(new D_34()); }
class C_35 { n = 1; get size(): number { return this.n; } }
class D_35 { size = 8; }
interface M_35 extends Map<string, number> { tag: string }
// O["s"] [Map<string, number>] | D_35
function f_35<O extends { s: Map<string, number> }>(m: O["s"] | D_35): string { return `${m.size}`; }
function form35(): string { return f_35<{ s: Map<string, number> }>(new Map([["a", 1]])) + f_35<{ s: Map<string, number> }>(new D_35()); }
class C_36 { n = 1; get size(): number { return this.n; } }
class D_36 { size = 8; }
interface M_36 extends Map<string, number> { tag: string }
// Readonly<T> [Map<string, number>] | D_36
function f_36<T extends Map<string, number>>(m: Readonly<T> | D_36): string { return `${m.size}`; }
function form36(): string { return f_36<Map<string, number>>(new Map([["a", 1]])) + f_36<Map<string, number>>(new D_36()); }
class C_37 { n = 1; get size(): number { return this.n; } }
class D_37 { size = 8; }
interface M_37 extends Map<string, number> { tag: string }
// Map<string, number> [Map<string, number>] | { size: number }
function f_37(m: Map<string, number> | { size: number }): string { return `${m.size}`; }
function form37(): string { return f_37(new Map([["a", 1]])) + f_37({ size: 6 }); }
class C_38 { n = 1; get size(): number { return this.n; } }
class D_38 { size = 8; }
interface M_38 extends Map<string, number> { tag: string }
// T [Map<string, number>] | { size: number }
function f_38<T extends Map<string, number>>(m: T | { size: number }): string { return `${m.size}`; }
function form38(): string { return f_38<Map<string, number>>(new Map([["a", 1]])) + f_38<Map<string, number>>({ size: 6 }); }
class C_39 { n = 1; get size(): number { return this.n; } }
class D_39 { size = 8; }
interface M_39 extends Map<string, number> { tag: string }
// (T & {}) [Map<string, number>] | { size: number }
function f_39<T extends Map<string, number>>(m: (T & {}) | { size: number }): string { return `${m.size}`; }
function form39(): string { return f_39<Map<string, number>>(new Map([["a", 1]])) + f_39<Map<string, number>>({ size: 6 }); }
class C_40 { n = 1; get size(): number { return this.n; } }
class D_40 { size = 8; }
interface M_40 extends Map<string, number> { tag: string }
// NoInfer<T> [Map<string, number>] | { size: number }
function f_40<T extends Map<string, number>>(m: NoInfer<T> | { size: number }): string { return `${m.size}`; }
function form40(): string { return f_40<Map<string, number>>(new Map([["a", 1]])) + f_40<Map<string, number>>({ size: 6 }); }
class C_41 { n = 1; get size(): number { return this.n; } }
class D_41 { size = 8; }
interface M_41 extends Map<string, number> { tag: string }
// O["s"] [Map<string, number>] | { size: number }
function f_41<O extends { s: Map<string, number> }>(m: O["s"] | { size: number }): string { return `${m.size}`; }
function form41(): string { return f_41<{ s: Map<string, number> }>(new Map([["a", 1]])) + f_41<{ s: Map<string, number> }>({ size: 6 }); }
class C_42 { n = 1; get size(): number { return this.n; } }
class D_42 { size = 8; }
interface M_42 extends Map<string, number> { tag: string }
// Readonly<T> [Map<string, number>] | { size: number }
function f_42<T extends Map<string, number>>(m: Readonly<T> | { size: number }): string { return `${m.size}`; }
function form42(): string { return f_42<Map<string, number>>(new Map([["a", 1]])) + f_42<Map<string, number>>({ size: 6 }); }
class C_43 { n = 1; get size(): number { return this.n; } }
class D_43 { size = 8; }
interface M_43 extends Map<string, number> { tag: string }
// Map<string, number> [Map<string, number>] | C_43
function f_43(m: Map<string, number> | C_43): string { return `${m.size}`; }
function form43(): string { return f_43(new Map([["a", 1]])) + f_43(new C_43()); }
class C_44 { n = 1; get size(): number { return this.n; } }
class D_44 { size = 8; }
interface M_44 extends Map<string, number> { tag: string }
// T [Map<string, number>] | C_44
function f_44<T extends Map<string, number>>(m: T | C_44): string { return `${m.size}`; }
function form44(): string { return f_44<Map<string, number>>(new Map([["a", 1]])) + f_44<Map<string, number>>(new C_44()); }
class C_45 { n = 1; get size(): number { return this.n; } }
class D_45 { size = 8; }
interface M_45 extends Map<string, number> { tag: string }
// (T & {}) [Map<string, number>] | C_45
function f_45<T extends Map<string, number>>(m: (T & {}) | C_45): string { return `${m.size}`; }
function form45(): string { return f_45<Map<string, number>>(new Map([["a", 1]])) + f_45<Map<string, number>>(new C_45()); }
class C_46 { n = 1; get size(): number { return this.n; } }
class D_46 { size = 8; }
interface M_46 extends Map<string, number> { tag: string }
// NoInfer<T> [Map<string, number>] | C_46
function f_46<T extends Map<string, number>>(m: NoInfer<T> | C_46): string { return `${m.size}`; }
function form46(): string { return f_46<Map<string, number>>(new Map([["a", 1]])) + f_46<Map<string, number>>(new C_46()); }
class C_47 { n = 1; get size(): number { return this.n; } }
class D_47 { size = 8; }
interface M_47 extends Map<string, number> { tag: string }
// O["s"] [Map<string, number>] | C_47
function f_47<O extends { s: Map<string, number> }>(m: O["s"] | C_47): string { return `${m.size}`; }
function form47(): string { return f_47<{ s: Map<string, number> }>(new Map([["a", 1]])) + f_47<{ s: Map<string, number> }>(new C_47()); }
class C_48 { n = 1; get size(): number { return this.n; } }
class D_48 { size = 8; }
interface M_48 extends Map<string, number> { tag: string }
// Readonly<T> [Map<string, number>] | C_48
function f_48<T extends Map<string, number>>(m: Readonly<T> | C_48): string { return `${m.size}`; }
function form48(): string { return f_48<Map<string, number>>(new Map([["a", 1]])) + f_48<Map<string, number>>(new C_48()); }
class C_49 { n = 1; get size(): number { return this.n; } }
class D_49 { size = 8; }
interface M_49 extends Map<string, number> { tag: string }
// C_49 [C_49] | Set<string>
function f_49(m: C_49 | Set<string>): string { return `${m.size}`; }
function form49(): string { return f_49(new C_49()) + f_49(new Set(["q"])); }
class C_50 { n = 1; get size(): number { return this.n; } }
class D_50 { size = 8; }
interface M_50 extends Map<string, number> { tag: string }
// T [C_50] | Set<string>
function f_50<T extends C_50>(m: T | Set<string>): string { return `${m.size}`; }
function form50(): string { return f_50<C_50>(new C_50()) + f_50<C_50>(new Set(["q"])); }
class C_51 { n = 1; get size(): number { return this.n; } }
class D_51 { size = 8; }
interface M_51 extends Map<string, number> { tag: string }
// (T & {}) [C_51] | Set<string>
function f_51<T extends C_51>(m: (T & {}) | Set<string>): string { return `${m.size}`; }
function form51(): string { return f_51<C_51>(new C_51()) + f_51<C_51>(new Set(["q"])); }
class C_52 { n = 1; get size(): number { return this.n; } }
class D_52 { size = 8; }
interface M_52 extends Map<string, number> { tag: string }
// NoInfer<T> [C_52] | Set<string>
function f_52<T extends C_52>(m: NoInfer<T> | Set<string>): string { return `${m.size}`; }
function form52(): string { return f_52<C_52>(new C_52()) + f_52<C_52>(new Set(["q"])); }
class C_53 { n = 1; get size(): number { return this.n; } }
class D_53 { size = 8; }
interface M_53 extends Map<string, number> { tag: string }
// O["s"] [C_53] | Set<string>
function f_53<O extends { s: C_53 }>(m: O["s"] | Set<string>): string { return `${m.size}`; }
function form53(): string { return f_53<{ s: C_53 }>(new C_53()) + f_53<{ s: C_53 }>(new Set(["q"])); }
class C_54 { n = 1; get size(): number { return this.n; } }
class D_54 { size = 8; }
interface M_54 extends Map<string, number> { tag: string }
// Readonly<T> [C_54] | Set<string>
function f_54<T extends C_54>(m: Readonly<T> | Set<string>): string { return `${m.size}`; }
function form54(): string { return f_54<C_54>(new C_54()) + f_54<C_54>(new Set(["q"])); }
class C_55 { n = 1; get size(): number { return this.n; } }
class D_55 { size = 8; }
interface M_55 extends Map<string, number> { tag: string }
// C_55 [C_55] | D_55
function f_55(m: C_55 | D_55): string { return `${m.size}`; }
function form55(): string { return f_55(new C_55()) + f_55(new D_55()); }
class C_56 { n = 1; get size(): number { return this.n; } }
class D_56 { size = 8; }
interface M_56 extends Map<string, number> { tag: string }
// T [C_56] | D_56
function f_56<T extends C_56>(m: T | D_56): string { return `${m.size}`; }
function form56(): string { return f_56<C_56>(new C_56()) + f_56<C_56>(new D_56()); }
class C_57 { n = 1; get size(): number { return this.n; } }
class D_57 { size = 8; }
interface M_57 extends Map<string, number> { tag: string }
// (T & {}) [C_57] | D_57
function f_57<T extends C_57>(m: (T & {}) | D_57): string { return `${m.size}`; }
function form57(): string { return f_57<C_57>(new C_57()) + f_57<C_57>(new D_57()); }
class C_58 { n = 1; get size(): number { return this.n; } }
class D_58 { size = 8; }
interface M_58 extends Map<string, number> { tag: string }
// NoInfer<T> [C_58] | D_58
function f_58<T extends C_58>(m: NoInfer<T> | D_58): string { return `${m.size}`; }
function form58(): string { return f_58<C_58>(new C_58()) + f_58<C_58>(new D_58()); }
class C_59 { n = 1; get size(): number { return this.n; } }
class D_59 { size = 8; }
interface M_59 extends Map<string, number> { tag: string }
// O["s"] [C_59] | D_59
function f_59<O extends { s: C_59 }>(m: O["s"] | D_59): string { return `${m.size}`; }
function form59(): string { return f_59<{ s: C_59 }>(new C_59()) + f_59<{ s: C_59 }>(new D_59()); }
class C_60 { n = 1; get size(): number { return this.n; } }
class D_60 { size = 8; }
interface M_60 extends Map<string, number> { tag: string }
// Readonly<T> [C_60] | D_60
function f_60<T extends C_60>(m: Readonly<T> | D_60): string { return `${m.size}`; }
function form60(): string { return f_60<C_60>(new C_60()) + f_60<C_60>(new D_60()); }
class C_61 { n = 1; get size(): number { return this.n; } }
class D_61 { size = 8; }
interface M_61 extends Map<string, number> { tag: string }
// C_61 [C_61] | { size: number }
function f_61(m: C_61 | { size: number }): string { return `${m.size}`; }
function form61(): string { return f_61(new C_61()) + f_61({ size: 6 }); }
class C_62 { n = 1; get size(): number { return this.n; } }
class D_62 { size = 8; }
interface M_62 extends Map<string, number> { tag: string }
// T [C_62] | { size: number }
function f_62<T extends C_62>(m: T | { size: number }): string { return `${m.size}`; }
function form62(): string { return f_62<C_62>(new C_62()) + f_62<C_62>({ size: 6 }); }
class C_63 { n = 1; get size(): number { return this.n; } }
class D_63 { size = 8; }
interface M_63 extends Map<string, number> { tag: string }
// (T & {}) [C_63] | { size: number }
function f_63<T extends C_63>(m: (T & {}) | { size: number }): string { return `${m.size}`; }
function form63(): string { return f_63<C_63>(new C_63()) + f_63<C_63>({ size: 6 }); }
class C_64 { n = 1; get size(): number { return this.n; } }
class D_64 { size = 8; }
interface M_64 extends Map<string, number> { tag: string }
// NoInfer<T> [C_64] | { size: number }
function f_64<T extends C_64>(m: NoInfer<T> | { size: number }): string { return `${m.size}`; }
function form64(): string { return f_64<C_64>(new C_64()) + f_64<C_64>({ size: 6 }); }
class C_65 { n = 1; get size(): number { return this.n; } }
class D_65 { size = 8; }
interface M_65 extends Map<string, number> { tag: string }
// O["s"] [C_65] | { size: number }
function f_65<O extends { s: C_65 }>(m: O["s"] | { size: number }): string { return `${m.size}`; }
function form65(): string { return f_65<{ s: C_65 }>(new C_65()) + f_65<{ s: C_65 }>({ size: 6 }); }
class C_66 { n = 1; get size(): number { return this.n; } }
class D_66 { size = 8; }
interface M_66 extends Map<string, number> { tag: string }
// Readonly<T> [C_66] | { size: number }
function f_66<T extends C_66>(m: Readonly<T> | { size: number }): string { return `${m.size}`; }
function form66(): string { return f_66<C_66>(new C_66()) + f_66<C_66>({ size: 6 }); }
class C_67 { n = 1; get size(): number { return this.n; } }
class D_67 { size = 8; }
interface M_67 extends Map<string, number> { tag: string }
// M_67 [M_67] | Set<string>
function f_67(m: M_67 | Set<string>): string { return `${m.size}`; }
function form67(): string { return f_67(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_67(new Set(["q"])); }
class C_68 { n = 1; get size(): number { return this.n; } }
class D_68 { size = 8; }
interface M_68 extends Map<string, number> { tag: string }
// T [M_68] | Set<string>
function f_68<T extends M_68>(m: T | Set<string>): string { return `${m.size}`; }
function form68(): string { return f_68<M_68>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_68<M_68>(new Set(["q"])); }
class C_69 { n = 1; get size(): number { return this.n; } }
class D_69 { size = 8; }
interface M_69 extends Map<string, number> { tag: string }
// (T & {}) [M_69] | Set<string>
function f_69<T extends M_69>(m: (T & {}) | Set<string>): string { return `${m.size}`; }
function form69(): string { return f_69<M_69>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_69<M_69>(new Set(["q"])); }
class C_70 { n = 1; get size(): number { return this.n; } }
class D_70 { size = 8; }
interface M_70 extends Map<string, number> { tag: string }
// NoInfer<T> [M_70] | Set<string>
function f_70<T extends M_70>(m: NoInfer<T> | Set<string>): string { return `${m.size}`; }
function form70(): string { return f_70<M_70>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_70<M_70>(new Set(["q"])); }
class C_71 { n = 1; get size(): number { return this.n; } }
class D_71 { size = 8; }
interface M_71 extends Map<string, number> { tag: string }
// O["s"] [M_71] | Set<string>
function f_71<O extends { s: M_71 }>(m: O["s"] | Set<string>): string { return `${m.size}`; }
function form71(): string { return f_71<{ s: M_71 }>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_71<{ s: M_71 }>(new Set(["q"])); }
class C_72 { n = 1; get size(): number { return this.n; } }
class D_72 { size = 8; }
interface M_72 extends Map<string, number> { tag: string }
// Readonly<T> [M_72] | Set<string>
function f_72<T extends M_72>(m: Readonly<T> | Set<string>): string { return `${m.size}`; }
function form72(): string { return f_72<M_72>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_72<M_72>(new Set(["q"])); }
class C_73 { n = 1; get size(): number { return this.n; } }
class D_73 { size = 8; }
interface M_73 extends Map<string, number> { tag: string }
// M_73 [M_73] | D_73
function f_73(m: M_73 | D_73): string { return `${m.size}`; }
function form73(): string { return f_73(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_73(new D_73()); }
class C_74 { n = 1; get size(): number { return this.n; } }
class D_74 { size = 8; }
interface M_74 extends Map<string, number> { tag: string }
// T [M_74] | D_74
function f_74<T extends M_74>(m: T | D_74): string { return `${m.size}`; }
function form74(): string { return f_74<M_74>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_74<M_74>(new D_74()); }
class C_75 { n = 1; get size(): number { return this.n; } }
class D_75 { size = 8; }
interface M_75 extends Map<string, number> { tag: string }
// (T & {}) [M_75] | D_75
function f_75<T extends M_75>(m: (T & {}) | D_75): string { return `${m.size}`; }
function form75(): string { return f_75<M_75>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_75<M_75>(new D_75()); }
class C_76 { n = 1; get size(): number { return this.n; } }
class D_76 { size = 8; }
interface M_76 extends Map<string, number> { tag: string }
// NoInfer<T> [M_76] | D_76
function f_76<T extends M_76>(m: NoInfer<T> | D_76): string { return `${m.size}`; }
function form76(): string { return f_76<M_76>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_76<M_76>(new D_76()); }
class C_77 { n = 1; get size(): number { return this.n; } }
class D_77 { size = 8; }
interface M_77 extends Map<string, number> { tag: string }
// O["s"] [M_77] | D_77
function f_77<O extends { s: M_77 }>(m: O["s"] | D_77): string { return `${m.size}`; }
function form77(): string { return f_77<{ s: M_77 }>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_77<{ s: M_77 }>(new D_77()); }
class C_78 { n = 1; get size(): number { return this.n; } }
class D_78 { size = 8; }
interface M_78 extends Map<string, number> { tag: string }
// Readonly<T> [M_78] | D_78
function f_78<T extends M_78>(m: Readonly<T> | D_78): string { return `${m.size}`; }
function form78(): string { return f_78<M_78>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_78<M_78>(new D_78()); }
class C_79 { n = 1; get size(): number { return this.n; } }
class D_79 { size = 8; }
interface M_79 extends Map<string, number> { tag: string }
// M_79 [M_79] | { size: number }
function f_79(m: M_79 | { size: number }): string { return `${m.size}`; }
function form79(): string { return f_79(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_79({ size: 6 }); }
class C_80 { n = 1; get size(): number { return this.n; } }
class D_80 { size = 8; }
interface M_80 extends Map<string, number> { tag: string }
// T [M_80] | { size: number }
function f_80<T extends M_80>(m: T | { size: number }): string { return `${m.size}`; }
function form80(): string { return f_80<M_80>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_80<M_80>({ size: 6 }); }
class C_81 { n = 1; get size(): number { return this.n; } }
class D_81 { size = 8; }
interface M_81 extends Map<string, number> { tag: string }
// (T & {}) [M_81] | { size: number }
function f_81<T extends M_81>(m: (T & {}) | { size: number }): string { return `${m.size}`; }
function form81(): string { return f_81<M_81>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_81<M_81>({ size: 6 }); }
class C_82 { n = 1; get size(): number { return this.n; } }
class D_82 { size = 8; }
interface M_82 extends Map<string, number> { tag: string }
// NoInfer<T> [M_82] | { size: number }
function f_82<T extends M_82>(m: NoInfer<T> | { size: number }): string { return `${m.size}`; }
function form82(): string { return f_82<M_82>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_82<M_82>({ size: 6 }); }
class C_83 { n = 1; get size(): number { return this.n; } }
class D_83 { size = 8; }
interface M_83 extends Map<string, number> { tag: string }
// O["s"] [M_83] | { size: number }
function f_83<O extends { s: M_83 }>(m: O["s"] | { size: number }): string { return `${m.size}`; }
function form83(): string { return f_83<{ s: M_83 }>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_83<{ s: M_83 }>({ size: 6 }); }
class C_84 { n = 1; get size(): number { return this.n; } }
class D_84 { size = 8; }
interface M_84 extends Map<string, number> { tag: string }
// Readonly<T> [M_84] | { size: number }
function f_84<T extends M_84>(m: Readonly<T> | { size: number }): string { return `${m.size}`; }
function form84(): string { return f_84<M_84>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_84<M_84>({ size: 6 }); }
class C_85 { n = 1; get size(): number { return this.n; } }
class D_85 { size = 8; }
interface M_85 extends Map<string, number> { tag: string }
// M_85 [M_85] | C_85
function f_85(m: M_85 | C_85): string { return `${m.size}`; }
function form85(): string { return f_85(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_85(new C_85()); }
class C_86 { n = 1; get size(): number { return this.n; } }
class D_86 { size = 8; }
interface M_86 extends Map<string, number> { tag: string }
// T [M_86] | C_86
function f_86<T extends M_86>(m: T | C_86): string { return `${m.size}`; }
function form86(): string { return f_86<M_86>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_86<M_86>(new C_86()); }
class C_87 { n = 1; get size(): number { return this.n; } }
class D_87 { size = 8; }
interface M_87 extends Map<string, number> { tag: string }
// (T & {}) [M_87] | C_87
function f_87<T extends M_87>(m: (T & {}) | C_87): string { return `${m.size}`; }
function form87(): string { return f_87<M_87>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_87<M_87>(new C_87()); }
class C_88 { n = 1; get size(): number { return this.n; } }
class D_88 { size = 8; }
interface M_88 extends Map<string, number> { tag: string }
// NoInfer<T> [M_88] | C_88
function f_88<T extends M_88>(m: NoInfer<T> | C_88): string { return `${m.size}`; }
function form88(): string { return f_88<M_88>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_88<M_88>(new C_88()); }
class C_89 { n = 1; get size(): number { return this.n; } }
class D_89 { size = 8; }
interface M_89 extends Map<string, number> { tag: string }
// O["s"] [M_89] | C_89
function f_89<O extends { s: M_89 }>(m: O["s"] | C_89): string { return `${m.size}`; }
function form89(): string { return f_89<{ s: M_89 }>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_89<{ s: M_89 }>(new C_89()); }
class C_90 { n = 1; get size(): number { return this.n; } }
class D_90 { size = 8; }
interface M_90 extends Map<string, number> { tag: string }
// Readonly<T> [M_90] | C_90
function f_90<T extends M_90>(m: Readonly<T> | C_90): string { return `${m.size}`; }
function form90(): string { return f_90<M_90>(Object.assign(new Map<string, number>([["a", 1]]), { tag: "t" })) + f_90<M_90>(new C_90()); }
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
    form49(),
    form50(),
    form51(),
    form52(),
    form53(),
    form54(),
    form55(),
    form56(),
    form57(),
    form58(),
    form59(),
    form60(),
    form61(),
    form62(),
    form63(),
    form64(),
    form65(),
    form66(),
    form67(),
    form68(),
    form69(),
    form70(),
    form71(),
    form72(),
    form73(),
    form74(),
    form75(),
    form76(),
    form77(),
    form78(),
    form79(),
    form80(),
    form81(),
    form82(),
    form83(),
    form84(),
    form85(),
    form86(),
    form87(),
    form88(),
    form89(),
    form90(),
  ].join("; ");
}
