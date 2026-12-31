// result: A1,b; A1,b; A1; A1,b,As; A1,b; 1111; 33{"v":3}17897b1; 11; 33{"v":3}17897b1; ok; ok; 1s; 1s; 1s; 1s; 1s; 1s; 1s; 1s; S1Bs; 11; 1; 1; 1; k; k; k; k; k; k; k; k; k; 1; 1; k; k; k; k; k; k; k; k; k; Bt,Bs; B4,undefined; 5,B4; 1 s ; 1; k; 1; 1; 1; 1; 1; 1; 1; 1; 1; 1; 1; 1; 1; 1undefined; 1; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; ok; 91; 945; 95; ok; ok; ok; ok; ok; ok; ok; 1; 4; 1; ok; ok; ok; ok; ok; ok; ok; ok; 4; a; 19; 1; 1; 1; 1; a2; a2; a2; a2; a2; a2; a2; aa; Ba; a; B; a; Ba; a2; a2; a2; anull; a3; a2; a2; 12; 1a; 3-431d1; ss; 101042n4; 4; 5
// A deferred conditional type, a narrowed `NoInfer<T>`, an indexed access of an
// object type and an interface over a class, each read through its bound beside
// other values, and a read-only view of a subclass's instance beside another
// instance of its base (I-598, INT-460).
class A_1 { v: number = 1; }
class B2_1 { v: string = "b"; }
function ff_1<T extends A_1>(m: NoInfer<T> | B2_1): string { if (m instanceof A_1) { return `A${m.v}`; } return `${m.v}`; }
function form1(): string { return [ff_1<A_1>(new A_1()), ff_1<A_1>(new B2_1())].join(); }
class A_2 { v: number = 1; }
class B2_2 { v: string = "b"; }
function ff_2<T extends A_2>(m: Required<T> | B2_2): string { if (m instanceof A_2) { return `A${m.v}`; } return `${m.v}`; }
function form2(): string { return [ff_2<A_2>(new A_2()), ff_2<A_2>(new B2_2())].join(); }
class A_3 { v: number = 1; }
class B2_3 { v: string = "b"; }
function ff_3<T extends A_3>(m: NoInfer<T>): string { if (m instanceof A_3) { return `A${m.v}`; } return "n"; }
function form3(): string { return [ff_3<A_3>(new A_3())].join(); }
class Box_4<X> { v: X; constructor(v: X) { this.v = v; } }
class B2_4 { v: string = "b"; }
function ff_4<T extends Box_4<number>>(m: NoInfer<T> | B2_4 | Box_4<string>): string { if (m instanceof Box_4) { return `A${m.v}`; } return `${m.v}`; }
function form4(): string { return [ff_4<Box_4<number>>(new Box_4(1)), ff_4<Box_4<number>>(new B2_4()), ff_4<Box_4<number>>(new Box_4("s"))].join(); }
class A_5 { v: number = 1; }
class B2_5 { v: string = "b"; }
function ff_5<T extends A_5>(m: T | B2_5): string { if (m instanceof A_5) { return `A${m.v}`; } return `${m.v}`; }
function form5(): string { return [ff_5<A_5>(new A_5()), ff_5<A_5>(new B2_5())].join(); }
class A_6 { v: number = 1; }
class B2_6 { w: string = "b"; }
function ff_6<T extends A_6>(m: NoInfer<T> | B2_6): number { if (m instanceof B2_6) { return 7; } return m.v; }
function g_6<T extends A_6>(m: NoInfer<T>): number { return m.v; }
function h_6<T extends A_6>(m: NoInfer<T> | undefined): number { return m ? m.v : 0; }
function i_6<T extends A_6>(m: NoInfer<T> | string): number { if (typeof m === "string") { return 1; } return m.v; }
function form6(): string { return `${ff_6<A_6>(new A_6())}${g_6<A_6>(new A_6())}${h_6<A_6>(new A_6())}${i_6<A_6>(new A_6())}`; }
class A_7 { v: number = 1; m(): number { return this.v; } }
class B2_7 { w: string = "b"; }
function ff_7<T extends A_7>(m: NoInfer<T> | B2_7): string { if (m instanceof B2_7) { return "b"; } const { v } = m; m.v = v + 1; m["v"]++; const n: NoInfer<T> = m; return `${m.m()}${n.v}${JSON.stringify(m)}`; }
function g_7<T extends number[]>(m: NoInfer<T> | string): number { if (typeof m === "string") { return 1; } let n = 0; for (const x of m) n += x; return n + m.length + m[0]! + m.map((x) => x).length; }
function h_7<T>(m: NoInfer<T> | null, d: T): T { if (m === null) { return d; } return m; }
function i_7<T extends () => number>(m: NoInfer<T> | undefined): number { if (!m) { return 0; } return m(); }
function j_7<T extends "a" | "b">(m: NoInfer<T> | undefined): string { switch (m) { case "a": return "A"; case undefined: return "u"; } return m + m.length; }
function form7(): string { return `${ff_7<A_7>(new A_7())}${g_7<number[]>([4, 5])}${h_7<number>(null, 8)}${h_7<number>(9, 8)}${i_7<() => number>(() => 7)}${j_7<"a" | "b">("b")}`; }
class A_8 { v: number = 1; m(): number { return this.v; } }
class B2_8 { w: string = "b"; }
function ff_8<T extends A_8>(m: NoInfer<T>): string { const { v } = m; return `${v}`; }
function f2_8<T extends A_8>(m: T | B2_8): string {  if (m instanceof B2_8) { return "b"; } const { v } = m; return `${v}`; }
function form8(): string { return `${ff_8<A_8>(new A_8())}${f2_8<A_8>(new A_8())}`; }
class A_9 { v: number = 1; m(): number { return this.v; } }
class B2_9 { w: string = "b"; }
function ff_9<T extends A_9>(m: NoInfer<T> | B2_9): string { if (m instanceof B2_9) { return "b"; } const v = m.v; m.v = v + 1; m["v"]++; const n: NoInfer<T> = m; return `${m.m()}${n.v}${JSON.stringify(m)}`; }
function g_9<T extends number[]>(m: NoInfer<T> | string): number { if (typeof m === "string") { return 1; } let n = 0; for (const x of m) n += x; return n + m.length + m[0]! + m.map((x) => x).length; }
function h_9<T>(m: NoInfer<T> | null, d: T): T { if (m === null) { return d; } return m; }
function i_9<T extends () => number>(m: NoInfer<T> | undefined): number { if (!m) { return 0; } return m(); }
function j_9<T extends "a" | "b">(m: NoInfer<T> | undefined): string { switch (m) { case "a": return "A"; case undefined: return "u"; } return m + m.length; }
function form9(): string { return `${ff_9<A_9>(new A_9())}${g_9<number[]>([4, 5])}${h_9<number>(null, 8)}${h_9<number>(9, 8)}${i_9<() => number>(() => 7)}${j_9<"a" | "b">("b")}`; }
class Box_10<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_10 extends Box_10<number> { extra = 2; override m(x?: number): number { return 5; } }
class Sub2_10<Q_10> extends Box_10<Q_10> { q = 1; }
class Oth_10 { v = 9; 0 = 8; w = 3; g = 4; m(): number { return 7; } f(): number { return 6; } }
interface IB_10<V> extends Box_10<V> { tag?: string }
interface IA_10<V> extends Array<V> { tag?: string }
type Q_10<T> = { readonly [K in keyof T]: T[K] };
type P_10<T> = { [K in keyof T]?: T[K] };
type Cond_10<T> = T extends string ? never : T;
function ff_10<T extends Box_10<number>>(m: Oth_10 | Q_10<Readonly<T & {}>> | IB_10<string>): string { return `${m?.v}`; }
function form10(): string { return "ok"; }
class Box_11<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_11 extends Box_11<number> { extra = 2; override m(x?: number): number { return 5; } }
class Sub2_11<Q_11> extends Box_11<Q_11> { q = 1; }
class Oth_11 { v = 9; 0 = 8; w = 3; g = 4; m(): number { return 7; } f(): number { return 6; } }
interface IB_11<V> extends Box_11<V> { tag?: string }
interface IA_11<V> extends Array<V> { tag?: string }
type Q_11<T> = { readonly [K in keyof T]: T[K] };
type P_11<T> = { [K in keyof T]?: T[K] };
type Cond_11<T> = T extends string ? never : T;
function ff_11<T extends Box_11<number>>(m: Oth_11 | Readonly<T> | IB_11<string>): string { return `${m.v}`; }
function form11(): string { return "ok"; }
class Box_12<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_12 extends Box_12<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_12<V> extends Box_12<V> { tag?: string }
type Q_12<T> = { readonly [K in keyof T]: T[K] };
type P_12<T> = { [K in keyof T]?: T[K] };
function ff_12<T extends Sub_12>(m: Q_12<Readonly<T & {}>> | Box_12<string>): string { const k: "v" | "w" = m.w > 0 ? "v" : "w"; return `${m[k]}`; }
function form12(): string { return ff_12<Sub_12>(new Sub_12(1))+ff_12<Sub_12>(new Box_12("s")); }
class Box_13<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_13 extends Box_13<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_13<V> extends Box_13<V> { tag?: string }
type Q_13<T> = { readonly [K in keyof T]: T[K] };
type P_13<T> = { [K in keyof T]?: T[K] };
function ff_13<T extends Sub_13>(m: Q_13<Readonly<T & {}>> | Box_13<string>): string { return `${[m].map((x) => x.v)}`; }
function form13(): string { return ff_13<Sub_13>(new Sub_13(1))+ff_13<Sub_13>(new Box_13("s")); }
class Box_14<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_14 extends Box_14<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_14<V> extends Box_14<V> { tag?: string }
type Q_14<T> = { readonly [K in keyof T]: T[K] };
type P_14<T> = { [K in keyof T]?: T[K] };
function ff_14<T extends Sub_14>(m: Readonly<T> | Box_14<string>): string { const k: "v" | "w" = m.w > 0 ? "v" : "w"; return `${m[k]}`; }
function form14(): string { return ff_14<Sub_14>(new Sub_14(1))+ff_14<Sub_14>(new Box_14("s")); }
class Box_15<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_15 extends Box_15<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_15<V> extends Box_15<V> { tag?: string }
type Q_15<T> = { readonly [K in keyof T]: T[K] };
type P_15<T> = { [K in keyof T]?: T[K] };
function ff_15<T extends Sub_15>(m: Q_15<T> | Box_15<string>): string { const k: "v" | "w" = m.w > 0 ? "v" : "w"; return `${m[k]}`; }
function form15(): string { return ff_15<Sub_15>(new Sub_15(1))+ff_15<Sub_15>(new Box_15("s")); }
class Box_16<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_16 extends Box_16<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_16<V> extends Box_16<V> { tag?: string }
type Q_16<T> = { readonly [K in keyof T]: T[K] };
type P_16<T> = { [K in keyof T]?: T[K] };
function ff_16<T extends Sub_16>(m: Q_16<Readonly<T>> | Box_16<string>): string { const k: "v" | "w" = m.w > 0 ? "v" : "w"; return `${m[k]}`; }
function form16(): string { return ff_16<Sub_16>(new Sub_16(1))+ff_16<Sub_16>(new Box_16("s")); }
class Box_17<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_17 extends Box_17<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_17<V> extends Box_17<V> { tag?: string }
type Q_17<T> = { readonly [K in keyof T]: T[K] };
type P_17<T> = { [K in keyof T]?: T[K] };
function ff_17<T extends Sub_17>(m: Q_17<Readonly<T & {}>> | Box_17<string>): string { return `${m.v}`; }
function form17(): string { return ff_17<Sub_17>(new Sub_17(1))+ff_17<Sub_17>(new Box_17("s")); }
class Box_18<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_18 extends Box_18<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_18<V> extends Box_18<V> { tag?: string }
type Q_18<T> = { readonly [K in keyof T]: T[K] };
type P_18<T> = { [K in keyof T]?: T[K] };
function ff_18<T extends Sub_18>(m: Q_18<T & {}> | Box_18<string>): string { const k: "v" | "w" = m.w > 0 ? "v" : "w"; return `${m[k]}`; }
function form18(): string { return ff_18<Sub_18>(new Sub_18(1))+ff_18<Sub_18>(new Box_18("s")); }
class Box_19<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_19 extends Box_19<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_19<V> extends Box_19<V> { tag?: string }
type Q_19<T> = { readonly [K in keyof T]: T[K] };
type P_19<T> = { [K in keyof T]?: T[K] };
function ff_19<T extends Sub_19>(m: Readonly<T & {}> | Box_19<string>): string { const k: "v" | "w" = m.w > 0 ? "v" : "w"; return `${m[k]}`; }
function form19(): string { return ff_19<Sub_19>(new Sub_19(1))+ff_19<Sub_19>(new Box_19("s")); }
class Box_20<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_20 extends Box_20<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_20<V> extends Box_20<V> { tag?: string }
type Q_20<T> = { readonly [K in keyof T]: T[K] };
type P_20<T> = { [K in keyof T]?: T[K] };
function ff_20<T extends Sub_20>(m: Q_20<Readonly<T & {}>> | Box_20<string>): string { if (m instanceof Sub_20) { return 'S' + m.v; } return 'B' + m.v; }
function form20(): string { return ff_20<Sub_20>(new Sub_20(1))+ff_20<Sub_20>(new Box_20("s")); }
class Box_21<V> { v: V; 0: V; readonly w = 1; constructor(v: V) { this.v = v; this[0] = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } f: () => V = () => this.v; opt?: number; }
class Sub_21 extends Box_21<number> { extra = 2; override m(x?: number): number { return 5; } }
interface IB_21<V> extends Box_21<V> { tag?: string }
type Q_21<T> = { readonly [K in keyof T]: T[K] };
type P_21<T> = { [K in keyof T]?: T[K] };
function ff_21<T extends Sub_21>(m: Q_21<Readonly<T & {}>> | Box_21<string>): string { return `${m.w}`; }
function form21(): string { return ff_21<Sub_21>(new Sub_21(1))+ff_21<Sub_21>(new Box_21("s")); }
class Box_22<V> { v: V; constructor(v: V) { this.v = v; } }
function ff_22<T extends Box_22<number>>(m: Readonly<T> | Box_22<string>): string { return `${[m].map((x) => x.v)}`; }
function form22(): string { return ff_22<Box_22<number>>(new Box_22(1)); }
class Box_23<V> { v: V; constructor(v: V) { this.v = v; } }
function ff_23<T extends Box_23<number>>(m: T | Box_23<string>): string { return `${[m].map((x) => x.v)}`; }
function form23(): string { return ff_23<Box_23<number>>(new Box_23(1)); }
class Box_24<V> { v: V; constructor(v: V) { this.v = v; } }
function ff_24(m: Box_24<number> | Box_24<string>): string { return `${[m].map((x) => x.v)}`; }
function form24(): string { return ff_24(new Box_24(1)); }
class Box_25<V> { v: V; constructor(v: V) { this.v = v; } }
const ff_25 = <T extends Box_25<number>>(m: Readonly<T> | Box_25<string>): string => "k";
function form25(): string { return ff_25<Box_25<number>>(new Box_25(1)); }
class Box_26<V> { v: V; constructor(v: V) { this.v = v; } }
function ff_26<T extends Box_26<number>>(m: Readonly<T> | Box_26<string>): string { const g = (x: Readonly<T> | Box_26<string>): string => "k"; return g(m); }
function form26(): string { return ff_26<Box_26<number>>(new Box_26(1)); }
class Box_27<V> { v: V; constructor(v: V) { this.v = v; } }
const ff_27 = <T extends { v: number }>(m: Readonly<T> | Box_27<string>): string => "k";
function form27(): string { return ff_27<{ v: number }>({ v: 1 }); }
class Box_28<V> { v: V; constructor(v: V) { this.v = v; } }
class Sub_28 extends Box_28<number> { extra = 2; }
type Q_28<T> = { readonly [K in keyof T]: T[K] };
const ff_28 = <T extends Box_28<number>>(m: Q_28<Readonly<T & {}>> | Box_28<string>): string => "k";
function form28(): string { return ff_28<Box_28<number>>(new Box_28(1)); }
class Box_29<V> { v: V; constructor(v: V) { this.v = v; } }
class Sub_29 extends Box_29<number> { extra = 2; }
type Q_29<T> = { readonly [K in keyof T]: T[K] };
const ff_29 = <T extends Box_29<number>>(m: Q_29<T & {}> | Box_29<string>): string => "k";
function form29(): string { return ff_29<Box_29<number>>(new Box_29(1)); }
class Box_30<V> { v: V; constructor(v: V) { this.v = v; } }
class Sub_30 extends Box_30<number> { extra = 2; }
type Q_30<T> = { readonly [K in keyof T]: T[K] };
const ff_30 = <T extends Sub_30>(m: Readonly<T> | Box_30<string>): string => "k";
function form30(): string { return ff_30<Sub_30>(new Sub_30(1)); }
class Box_31<V> { v: V; constructor(v: V) { this.v = v; } }
class Sub_31 extends Box_31<number> { extra = 2; }
type Q_31<T> = { readonly [K in keyof T]: T[K] };
const ff_31 = <T extends Box_31<number>>(m: Q_31<Readonly<T>> | Box_31<string>): string => "k";
function form31(): string { return ff_31<Box_31<number>>(new Box_31(1)); }
class Box_32<V> { v: V; constructor(v: V) { this.v = v; } }
class Sub_32 extends Box_32<number> { extra = 2; }
type Q_32<T> = { readonly [K in keyof T]: T[K] };
const ff_32 = <T extends Box_32<number>>(m: Readonly<T & {}> | Box_32<string>): string => "k";
function form32(): string { return ff_32<Box_32<number>>(new Box_32(1)); }
class Box_33<V> { v: V; constructor(v: V) { this.v = v; } }
class Sub_33 extends Box_33<number> { extra = 2; }
type Q_33<T> = { readonly [K in keyof T]: T[K] };
const ff_33 = <T extends Box_33<number>>(m: Q_33<T> | Box_33<string>): string => "k";
function form33(): string { return ff_33<Box_33<number>>(new Box_33(1)); }
class Box_34<V> { v: V; constructor(v: V) { this.v = v; } }
class Sub_34 extends Box_34<number> { extra = 2; }
type Q_34<T> = { readonly [K in keyof T]: T[K] };
const ff_34 = <T extends Box_34<number>>(m: Q_34<Readonly<T & {}>> | Box_34<string>): string => `${m.v}`;
function form34(): string { return ff_34<Box_34<number>>(new Box_34(1)); }
class Box_35<V> { v: V; constructor(v: V) { this.v = v; } }
class Sub_35 extends Box_35<number> { extra = 2; }
type Q_35<T> = { readonly [K in keyof T]: T[K] };
const ff_35 = <T extends Box_35<number>>(m: Q_35<Readonly<T & {}>> | Box_35<string>): string => { const k: "v" = "v"; return `${m[k]}`; };
function form35(): string { return ff_35<Box_35<number>>(new Box_35(1)); }
class Box_36<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } }
class Sub_36 extends Box_36<number> { extra = 2; }
type Q_36<T> = { readonly [K in keyof T]: T[K] };
const ff_36 = <T extends Sub_36>(m: Q_36<Readonly<T & {}>> | Box_36<string>): string => "k";
function form36(): string { return ff_36<Sub_36>(new Sub_36(1)); }
class Box_37<V> { v: V; readonly w = 1; constructor(v: V) { this.v = v; } }
class Sub_37 extends Box_37<number> { extra = 2; }
type Q_37<T> = { readonly [K in keyof T]: T[K] };
const ff_37 = <T extends Sub_37>(m: Q_37<Readonly<T & {}>> | Box_37<string>): string => "k";
function form37(): string { return ff_37<Sub_37>(new Sub_37(1)); }
class Box_38<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } }
class Sub_38 extends Box_38<number> { extra = 2; }
type Q_38<T> = { readonly [K in keyof T]: T[K] };
const ff_38 = <T extends Sub_38>(m: Q_38<Readonly<T & {}>> | Box_38<string>): string => "k";
function form38(): string { return ff_38<Sub_38>(new Sub_38(1)); }
class Box_39<V> { v: V; constructor(v: V) { this.v = v; } m(x?: number): V { return this.v; } }
class Sub_39 extends Box_39<number> { extra = 2; }
type Q_39<T> = { readonly [K in keyof T]: T[K] };
const ff_39 = <T extends Sub_39>(m: Q_39<Readonly<T & {}>> | Box_39<string>): string => "k";
function form39(): string { return ff_39<Sub_39>(new Sub_39(1)); }
class Box_40<V> { v: V; constructor(v: V) { this.v = v; } f: () => V = () => this.v; }
class Sub_40 extends Box_40<number> { extra = 2; }
type Q_40<T> = { readonly [K in keyof T]: T[K] };
const ff_40 = <T extends Sub_40>(m: Q_40<Readonly<T & {}>> | Box_40<string>): string => "k";
function form40(): string { return ff_40<Sub_40>(new Sub_40(1)); }
class Box_41<V> { v: V; constructor(v: V) { this.v = v; } opt?: number; }
class Sub_41 extends Box_41<number> { extra = 2; }
type Q_41<T> = { readonly [K in keyof T]: T[K] };
const ff_41 = <T extends Sub_41>(m: Q_41<Readonly<T & {}>> | Box_41<string>): string => "k";
function form41(): string { return ff_41<Sub_41>(new Sub_41(1)); }
class Box_42<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } }
class Sub_42 extends Box_42<number> { extra = 2; }
type Q_42<T> = { readonly [K in keyof T]: T[K] };
const ff_42 = <T extends Sub_42>(m: Q_42<T> | Box_42<string>): string => "k";
function form42(): string { return ff_42<Sub_42>(new Sub_42(1)); }
class Box_43<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } }
class Sub_43 extends Box_43<number> { extra = 2; }
type Q_43<T> = { readonly [K in keyof T]: T[K] };
const ff_43 = <T extends Sub_43>(m: Readonly<T> | Box_43<string>): string => "k";
function form43(): string { return ff_43<Sub_43>(new Sub_43(1)); }
class Box_44<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } }
class Sub_44 extends Box_44<number> { extra = 2; }
type Q_44<T> = { readonly [K in keyof T]: T[K] };
const ff_44 = <T extends Sub_44>(m: Q_44<Readonly<T>> | Box_44<string>): string => "k";
function form44(): string { return ff_44<Sub_44>(new Sub_44(1)); }
class Box_45<V> { v: V; constructor(v: V) { this.v = v; } m(): V { return this.v; } }
class Sub_45 extends Box_45<number> { x = 2; }
class Thd_45<V> { v?: V; t = 3; }
function ff_45<T1 extends Box_45<string>, T2 extends Box_45<string>>(m: Required<T2> | Required<T1>): string { if (m instanceof Box_45) { return `B${m.v}`; } return `${m.v}`; }
function form45(): string { return [ff_45<Box_45<string>,Box_45<string>>(new Box_45("t")), ff_45<Box_45<string>,Box_45<string>>(new Box_45("s"))].join(); }
class Box_46<V> { v: V; constructor(v: V) { this.v = v; } m(): V { return this.v; } }
class Sub_46 extends Box_46<number> { x = 2; }
class Thd_46<V> { v?: V; t = 3; }
function ff_46<T1 extends Thd_46<string>, T2 extends Thd_46<number>>(m: Sub_46 | NoInfer<T1> | NoInfer<T2>): string { if (m instanceof Box_46) { return `B${m.v}`; } return `${m.v}`; }
function form46(): string { return [ff_46<Thd_46<string>, Thd_46<number>>(new Sub_46(4)), ff_46<Thd_46<string>,Thd_46<number>>(new Thd_46<string>())].join(); }
class Box_47<V> { v: V; constructor(v: V) { this.v = v; } m(): V { return this.v; } }
class Sub_47 extends Box_47<number> { x = 2; }
class Thd_47<V> { v?: V; t = 3; }
function ff_47<T2 extends Sub_47>(m: { v: number; m(): number } | NoInfer<T2>): string { if (m instanceof Box_47) { return `B${m.v}`; } return `${m.v}`; }
function form47(): string { return [ff_47<Sub_47>({ v: 5, m: () => 6 }), ff_47<Sub_47>(new Sub_47(4))].join(); }
class Box_48<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_48 extends Box_48<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_48<T> = { readonly [K in keyof T]: T[K] } ;
function ff_48<T extends Sub_48>(m: Q_48<Readonly<T & {} >> | Box_48<string>): string { return `${[m].map((x) => x.v)} `; }
function form48(): string { return ff_48<Sub_48>(new Sub_48(1))+ff_48<Sub_48>(new Box_48("s")); }
class Box_49<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_49 extends Box_49<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_49<T> = { readonly [K in keyof T]: T[K] } ;
function ff_49<T extends Sub_49>(m: Q_49<Readonly<T & {} >> | Box_49<string>): string { return `${m.v}`; }
function form49(): string { return ff_49<Sub_49>(new Sub_49(1)); }
class Box_50<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_50 extends Box_50<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_50<T> = { readonly [K in keyof T]: T[K] } ;
function ff_50<T extends Sub_50>(m: Q_50<Readonly<T & {} >> | Box_50<string>): string { const g = (x: Q_50<Readonly<T & {} >> | Box_50<string>) => "k"; return g(m); }
function form50(): string { return ff_50<Sub_50>(new Sub_50(1)); }
class Box_51<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_51 extends Box_51<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_51<T> = { readonly [K in keyof T]: T[K] } ;
function ff_51<T extends Sub_51>(m: Q_51<Readonly<T & {} >> | Box_51<string>): string { return `${[m].map((x) => 1)}`; }
function form51(): string { return ff_51<Sub_51>(new Sub_51(1)); }
class Box_52<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_52 extends Box_52<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_52<T> = { readonly [K in keyof T]: T[K] } ;
function ff_52<T extends Sub_52>(m: Q_52<Readonly<T & {} >> | Box_52<string>): string { const x = m; const g = () => x.v; return `${g()}`; }
function form52(): string { return ff_52<Sub_52>(new Sub_52(1)); }
class Box_53<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_53 extends Box_53<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_53<T> = { readonly [K in keyof T]: T[K] } ;
function ff_53<T extends Sub_53>(m: Q_53<Readonly<T>> | Box_53<string>): string { return `${[m].map((x) => x.v)}`; }
function form53(): string { return ff_53<Sub_53>(new Sub_53(1)); }
class Box_54<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_54 extends Box_54<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_54<T> = { readonly [K in keyof T]: T[K] } ;
function ff_54<T extends Sub_54>(m: Readonly<T> | Box_54<string>): string { return `${[m].map((x) => x.v)}`; }
function form54(): string { return ff_54<Sub_54>(new Sub_54(1)); }
class Box_55<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_55 extends Box_55<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_55<T> = { readonly [K in keyof T]: T[K] } ;
function ff_55<T extends Box_55<number>>(m: Readonly<T> | Box_55<string>): string { return `${[m].map((x) => x.v)}`; }
function form55(): string { return ff_55(new Sub_55(1)); }
class Box_56<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_56 extends Box_56<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_56<T> = { readonly [K in keyof T]: T[K] } ;
function ff_56<T extends Sub_56>(m: T | Box_56<string>): string { return `${[m].map((x) => x.v)}`; }
function form56(): string { return ff_56(new Sub_56(1)); }
class Box_57<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_57 extends Box_57<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_57<T> = { readonly [K in keyof T]: T[K] } ;
function ff_57<T extends Sub_57>(m: Readonly<T> | Box_57<string>): string { return `${[m].map((x) => x.v)}`; }
function form57(): string { return ff_57(new Sub_57(1)); }
class Box_58<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_58 extends Box_58<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_58<T> = { readonly [K in keyof T]: T[K] } ;
function ff_58<T>(m: Readonly<Sub_58> | Box_58<string>): string { return `${[m].map((x) => x.v)}`; }
function form58(): string { return ff_58(new Sub_58(1)); }
class Box_59<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_59 extends Box_59<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_59<T> = { readonly [K in keyof T]: T[K] } ;
function ff_59<T extends Sub_59>(m: Q_59<T> | Box_59<string>): string { return `${[m].map((x) => x.v)}`; }
function form59(): string { return ff_59(new Sub_59(1)); }
class Box_60<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_60 extends Box_60<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_60<T> = { readonly [K in keyof T]: T[K] } ;
function ff_60<T extends Sub_60>(m: T & {} | Box_60<string>): string { return `${[m].map((x) => x.v)}`; }
function form60(): string { return ff_60(new Sub_60(1)); }
class Box_61<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_61 extends Box_61<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_61<T> = { readonly [K in keyof T]: T[K] } ;
function ff_61<T extends Sub_61>(m: NoInfer<T> | Box_61<string>): string { return `${[m].map((x) => x.v)}`; }
function form61(): string { return ff_61(new Sub_61(1)); }
class Box_62<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_62 extends Box_62<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_62<T> = { readonly [K in keyof T]: T[K] } ;
function ff_62<T extends Box_62<number>>(m: T & {} | Box_62<string>): string { return `${[m].map((x) => x.v)}`; }
function form62(): string { return ff_62(new Sub_62(1)); }
class Box_63<V> { v: V; constructor(v: V) { this.v = v; } get g(): V { return this.v; } set g(x: V) { this.v = x; } m(x?: number): V { return this.v; } }
class Sub_63 extends Box_63<number> { extra = 2; override m(x?: number): number { return 5; } }
type Q_63<T> = { readonly [K in keyof T]: T[K] } ;
function ff_63<T>(m: Readonly<Box_63<number>> | Box_63<string>): string { return `${[m].map((x) => x.v)}`; }
function form63(): string { return ff_63(new Sub_63(1)); }
class A_64 { v: number = 1; }
type Cond_64<T> = T extends string ? never : T;
function ff_64<T extends A_64>(m: NoInfer<T> | undefined): string { return `${m?.v}`; }
function g_64<T extends A_64>(m: number[] | Cond_64<T>): string { if (Array.isArray(m)) { return `${m[0]}`; } return `${m.v}`; }
function form64(): string { return ff_64<A_64>(new A_64()) + ff_64<A_64>(undefined); }
class A_65 { v: number = 1; }
type Cond_65<T> = T extends string ? never : T;
function g_65<T extends A_65>(m: number[] | Cond_65<T>): string { if (Array.isArray(m)) { return `${m[0]}`; } return `${m.v}`; }
function form65(): string { return g_65<A_65>([1]); }
class A_66 { v: number = 1; }
type Cond_66<T> = T extends string ? never : T;
function g_66<T extends A_66>(m: Cond_66<T>): string { return `${m.v}`; }
function form66(): string { return "ok"; }
type Cond_67<T> = T extends string ? never : T;
function g_67<T extends { v: number }>(m: Cond_67<T>): string { return `${m.v}`; }
function form67(): string { return "ok"; }
type Cond_68<T> = T extends string ? never : T;
function g_68<T extends { v: number }>(m: Exclude<T, string>, n: Extract<T, object>): string { const { v } = m; return `${n.v}${m["v"]}${v}`; }
function form68(): string { return "ok"; }
class A_69 { v = 1; m(): number { return this.v; } }
class M2_69 extends Map<string, number> { q = 1; }
type Cond_69<T> = T extends string ? never : T;
function g_69<T extends { v: number; f: () => number }>(m: Cond_69<T>, n: Extract<T, object>): string { const { v } = m; return `${n.v}${m["v"]}${v}${m.f()}${n.f()}`; }
function h_69<T extends A_69>(m: Cond_69<T>): string { m.v = 4; m.v += 1; return `${m.m()}${m.v}`; }
function i_69<T extends number[]>(m: Exclude<T, string>): string { let n = 0; for (const x of m) n += x; return `${m.length}${m.map((x) => x + 1)}${m[0]}${n}`; }
function j_69<T extends Map<string, number>>(m: Extract<T, object>): string { return `${m.size}${m.get("a")}`; }
function form69(): string { const a = new A_69(); return "ok"; }
class A_70 { v = 1; m(): number { return this.v; } }
type Cond_70<T> = T extends string ? never : T;
function g_70<T extends { v: number; f: () => number }>(m: Cond_70<T>, n: Extract<T, object>): string { const { v } = m; return `${n.v}${m["v"]}${v}`; }
function form70(): string { return "ok"; }
class A_71 { v = 1; m(): number { return this.v; } }
type Cond_71<T> = T extends string ? never : T;
function g_71<T extends { v: number; f: () => number }>(m: Cond_71<T>): string { return `${m.f()}`; }
function form71(): string { return "ok"; }
class A_72 { v = 1; m(): number { return this.v; } }
type Cond_72<T> = T extends string ? never : T;
function h_72<T extends A_72>(m: Cond_72<T>): string { return `${m.m()}${m.v}`; }
function form72(): string { return "ok"; }
class A_73 { v = 1; m(): number { return this.v; } }
type Cond_73<T> = T extends string ? never : T;
function h_73<T extends A_73>(m: Cond_73<T>): string { m.v = 4; return "k"; }
function form73(): string { return "ok"; }
class A_74 { v = 1; m(): number { return this.v; } }
type Cond_74<T> = T extends string ? never : T;
function h_74<T extends A_74>(m: Cond_74<T>): string { m.v += 4; return "k"; }
function form74(): string { return "ok"; }
class A_75 { v = 1; m(): number { return this.v; } }
type Cond_75<T> = T extends string ? never : T;
function i_75<T extends number[]>(m: Exclude<T, string>): string { let n = 0; for (const x of m) n += x; return `${n}`; }
function form75(): string { return "ok"; }
class A_76 { v = 1; m(): number { return this.v; } }
type Cond_76<T> = T extends string ? never : T;
function i_76<T extends number[]>(m: Exclude<T, string>): string { return `${m.length}`; }
function form76(): string { return "ok"; }
class A_77 { v = 1; m(): number { return this.v; } }
type Cond_77<T> = T extends string ? never : T;
function i_77<T extends number[]>(m: Exclude<T, string>): string { return `${m.map((x) => x + 1)}`; }
function form77(): string { return "ok"; }
class A_78 { v = 1; m(): number { return this.v; } }
type Cond_78<T> = T extends string ? never : T;
function i_78<T extends number[]>(m: Exclude<T, string>): string { return `${m[0]}`; }
function form78(): string { return "ok"; }
class A_79 { v = 1; m(): number { return this.v; } }
type Cond_79<T> = T extends string ? never : T;
function j_79<T extends Map<string, number>>(m: Extract<T, object>): string { return `${m.size}`; }
function form79(): string { return "ok"; }
class A_80 { v = 1; m(): number { return this.v; } }
type Cond_80<T> = T extends string ? never : T;
function j_80<T extends Map<string, number>>(m: Extract<T, object>): string { return `${m.get("a")}`; }
function form80(): string { return "ok"; }
class A_81 { v = 1; m(): number { return this.v; } }
type Cond_81<T> = T extends string ? never : T;
function i_81<T extends string>(m: Extract<T, string>): string { return `${m.length}${m.at(0)}${m[0]}`; }
function form81(): string { return "ok"; }
class A_82 { v = 1; m(): number { return this.v; } }
type Cond_82<T> = T extends string ? never : T;
function h_82<T extends A_82>(m: Cond_82<T>): string { const { v } = m; return `${v}`; }
function form82(): string { return "ok"; }
class A_83 { v = 1; m(): number { return this.v; } }
type Cond_83<T> = T extends string ? never : T;
function i_83<T extends number[]>(m: Exclude<T, string>): string { const [a] = m; const b = [...m]; return `${a}${b.length}`; }
function form83(): string { return "ok"; }
class A_84 { v = 1; m(): number { return this.v; } }
type Cond_84<T> = T extends string ? never : T;
function i_84<T extends () => number>(m: Exclude<T, string>): string { return `${m()}`; }
function form84(): string { return "ok"; }
type Cond_85<T> = T extends string ? never : T;
class Sub_85 { v = 1; }
class Oth_85 { v = 9; }
function ff_85<T extends Sub_85>(m: Cond_85<T> | Oth_85): string { if (Array.isArray(m)) { return `${m.length}`; } return `${m.v}`; }
function form85(): string { return ff_85<Sub_85>(new Oth_85()) + ff_85<Sub_85>(new Sub_85()); }
class Box_86<V> { v: V; opt?: number; constructor(v: V) { this.v = v; } }
class Oth_86 { v = 9; }
function ff_86<T extends Box_86<number>>(m: Readonly<T> | Oth_86): string { return `${m.v}`; }
function form86(): string { return ff_86<Box_86<number>>(new Oth_86()) + ff_86<Box_86<number>>(new Box_86(4)) + ff_86<Box_86<number>>({ v: 5, opt: 1 }); }
class Box_87<V> { v: V; opt?: number; constructor(v: V) { this.v = v; } }
class Oth_87 { v = 9; }
function ff_87(m: Required<Box_87<number>> | Oth_87): string { return `${m.v}`; }
function form87(): string { return ff_87(new Oth_87()) + ff_87({ v: 5, opt: 1 }); }
class Box_88<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_88<V> extends Box_88<V> { tag?: string }
class Oth_88 { v = 9; 0 = 8; }
function ff_88<T extends IB_88<number>>(m: Extract<T, object> | Box_88<string>): string { return `${m.v}`; }
function form88(): string { return "ok"; }
class Box_89<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_89<V> extends Box_89<V> { tag?: string }
class Oth_89 { v = 9; 0 = 8; }
function ff_89<T extends IB_89<number>>(m: Extract<T, object> | Oth_89): string { return `${m.v}`; }
function form89(): string { return "ok"; }
class Box_90<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_90<V> extends Box_90<V> { tag?: string }
class Oth_90 { v = 9; 0 = 8; }
function ff_90<T extends IB_90<number>>(m: (T extends string ? never : T) | Box_90<string>): string { return `${m.v}`; }
function form90(): string { return "ok"; }
class Box_91<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_91<V> extends Box_91<V> { tag?: string }
class Oth_91 { v = 9; 0 = 8; }
function ff_91<T extends IB_91<number>>(m: (T & {}) | Box_91<string>): string { return `${m.v}`; }
function form91(): string { return "ok"; }
class Box_92<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_92<V> extends Box_92<V> { tag?: string }
class Oth_92 { v = 9; 0 = 8; }
function ff_92<T extends IB_92<number>>(m: Required<T> | Box_92<string>): string { return `${m.v}`; }
function form92(): string { return "ok"; }
class Box_93<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_93<V> extends Box_93<V> { tag?: string }
class Oth_93 { v = 9; 0 = 8; }
function ff_93<T extends IB_93<number>>(m: Extract<T, object> | Box_93<string>): string { return `${m.m()}`; }
function form93(): string { return "ok"; }
class Box_94<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_94<V> extends Box_94<V> { tag?: string }
class Oth_94 { v = 9; 0 = 8; }
function ff_94<T extends IB_94<number>>(m: Extract<T, object> | Box_94<string>): string { const { v } = m; return `${v}`; }
function form94(): string { return "ok"; }
class Box_95<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_95<V> extends Box_95<V> { tag?: string }
class Oth_95 { v = 9; 0 = 8; }
function ff_95<T extends [number, number]>(m: Box_95<number> | (T & {})): string { return `${m[0]}`; }
function form95(): string { return ff_95<[number, number]>([1,2]); }
class Box_96<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_96<V> extends Box_96<V> { tag?: string }
class Oth_96 { v = 9; 0 = 8; }
function ff_96<T extends IB_96<number>>(m: (T & {}) | [number, string]): string { return `${m[0]}`; }
function form96(): string { return ff_96<IB_96<number>>([4, "x"]); }
class Box_97<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_97<V> extends Box_97<V> { tag?: string }
class Oth_97 { v = 9; 0 = 8; }
function ff_97<T extends IB_97<number>>(m: Readonly<T> | [number, string]): string { return `${m[0]}`; }
function form97(): string { return ff_97<IB_97<number>>(Object.assign(new Box_97(1), { tag: "t" })); }
class Box_98<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_98<V> extends Box_98<V> { tag?: string }
class Oth_98 { v = 9; 0 = 8; }
interface MM_98 extends Map<string, number> { tag: string }
function ff_98<T extends MM_98>(m: Extract<T, object> | Set<string>): string { return `${m.size}`; }
function form98(): string { return "ok"; }
class Box_99<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_99<V> extends Box_99<V> { tag?: string }
class Oth_99 { v = 9; 0 = 8; }
interface MM_99 extends Map<string, number> { tag: string }
function ff_99<T extends MM_99>(m: Exclude<T, string> | Set<string>): string { return `${m.size}`; }
function form99(): string { return "ok"; }
class Box_100<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_100<V> extends Box_100<V> { tag?: string }
class Oth_100 { v = 9; 0 = 8; }
interface MM_100 extends Map<string, number> { tag: string }
function ff_100<T extends MM_100>(m: Exclude<T, string> | Oth_100 | string): string { return typeof m === "string" ? m : m instanceof Oth_100 ? "o" : `${m.size}`; }
function form100(): string { return "ok"; }
class Box_101<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_101<V> extends Box_101<V> { tag?: string }
class Oth_101 { v = 9; 0 = 8; }
interface MM_101 extends Map<string, number> { tag: string }
function ff_101<T extends MM_101>(m: Exclude<T, string> | { size: number }): string { return `${m.size}`; }
function form101(): string { return "ok"; }
class Box_102<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_102<V> extends Box_102<V> { tag?: string }
class Oth_102 { v = 9; 0 = 8; }
interface I_102 { v: number }
interface J_102 extends I_102 { t: string }
function ff_102<T extends J_102>(m: Extract<T, object> | Oth_102): string { return `${m.v}`; }
function form102(): string { return "ok"; }
class Box_103<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_103<V> extends Box_103<V> { tag?: string }
class Oth_103 { v = 9; 0 = 8; }
function ff_103<T extends Box_103<number>>(m: Extract<T, object> | Box_103<string>): string { return `${m.v}`; }
function form103(): string { return "ok"; }
class Box_104<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_104<V> extends Box_104<V> { tag?: string }
class Oth_104 { v = 9; 0 = 8; }
interface MM_104 extends Map<string, number> { tag: string }
function ff_104<O extends { s: MM_104 }, K extends "s">(m: O[K] | Set<string>): string { return `${m.size}`; }
function form104(): string { return "ok"; }
class Box_105<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_105<V> extends Box_105<V> { tag?: string }
class Oth_105 { v = 9; 0 = 8; }
interface MM_105 extends Map<string, number> { tag: string }
function ff_105<T extends MM_105>(m: Extract<T, object>): string { return `${m.size}`; }
function form105(): string { return "ok"; }
class Box_106<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } }
interface IB_106<V> extends Box_106<V> { tag?: string }
function ff_106<T extends IB_106<number>>(m: (T & {}) | [number, string]): string { return `${m[0]}`; }
function form106(): string { return ff_106<IB_106<number>>([4, "x"]); }
class Box_107<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } }
interface IB_107<V> extends Box_107<V> { tag?: string }
function ff_107<T extends IB_107<number>>(m: NonNullable<T> | RegExpMatchArray): string { const { 0: z } = m; return `${z}`; }
function form107(): string { return ff_107<IB_107<number>>("ab".match(/a/)!); }
class Box_108<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_108<V> extends Box_108<V> { tag?: string }
class Oth_108 { v = 9; 0 = 8; }
function ff_108<T extends Box_108<number>>(m: (T & { v: number }) | Oth_108): string { return `${m.v}`; }
function form108(): string { return ff_108<Box_108<number>>(new Box_108(1)) + ff_108<Box_108<number>>(new Oth_108()); }
class Box_109<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_109<V> extends Box_109<V> { tag?: string }
class Oth_109 { v = 9; 0 = 8; }
function ff_109<T extends Box_109<number>>(m: (T & { m(): number }) | Oth_109 | Box_109<string>): string { return m instanceof Oth_109 ? "" : `${m.m()}`; }
function form109(): string { return ff_109<Box_109<number>>(new Box_109(1)) + ff_109<Box_109<number>>(new Oth_109()); }
class Box_110<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_110<V> extends Box_110<V> { tag?: string }
class Oth_110 { v = 9; 0 = 8; }
function ff_110<T extends Box_110<number>>(m: (T & { v: number }) | { v: number }): string { return `${m.v}`; }
function form110(): string { return ff_110<Box_110<number>>(new Box_110(1)); }
class Box_111<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_111<V> extends Box_111<V> { tag?: string }
class Oth_111 { v = 9; 0 = 8; }
function ff_111<T extends Box_111<number>>(m: (T & { v: number; e?: 1 }) | T | Oth_111): string { return `${m.v}`; }
function form111(): string { return ff_111<Box_111<number>>(new Box_111(1)); }
class Box_112<V> { v: V; 0: V; constructor(v: V) { this.v = v; this[0] = v; } m(): V { return this.v; } }
interface IB_112<V> extends Box_112<V> { tag?: string }
class Oth_112 { v = 9; 0 = 8; }
type HasV_112 = { v: number };
function ff_112<T extends Box_112<number>>(m: T | Oth_112): string { if (g_112(m)) { return `${m.v}`; } return ""; }
function g_112(x: object): x is HasV_112 { return "v" in x && typeof x.v === "number"; }
function form112(): string { return ff_112<Box_112<number>>(new Box_112(1)); }
class Box_113<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_113 { v = 9; f = (): number => 3; }
class Thd_113<V> { v: V | null = null; f(): number { return 2; } }
function ff_113<T extends Thd_113<number>, U extends Box_113<string>>(m: (T & {}) | (U & {})): string { return `${m.f()}`; }
function form113(): string { return ff_113(new Box_113("a")) + ff_113(new Thd_113<number>()); }
class Box_114<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_114 { v = 9; f = (): number => 3; }
class Thd_114<V> { v: V | null = null; f(): number { return 2; } }
function ff_114<T extends Thd_114<number>>(m: (T & {}) | Box_114<string>): string { return `${m.f()}`; }
function form114(): string { return ff_114(new Box_114("a")) + ff_114(new Thd_114<number>()); }
class Box_115<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_115 { v = 9; f = (): number => 3; }
class Thd_115<V> { v: V | null = null; f(): number { return 2; } }
function ff_115<T extends Box_115<string>>(m: (T & {}) | Thd_115<number>): string { return `${m.f()}`; }
function form115(): string { return ff_115(new Box_115("a")) + ff_115(new Thd_115<number>()); }
class Box_116<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_116 { v = 9; f = (): number => 3; }
class Thd_116<V> { v: V | null = null; f(): number { return 2; } }
function ff_116<T extends Box_116<string>>(m: T | Thd_116<number>): string { return `${m.f()}`; }
function form116(): string { return ff_116(new Box_116("a")) + ff_116(new Thd_116<number>()); }
class Box_117<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_117 { v = 9; f = (): number => 3; }
class Thd_117<V> { v: V | null = null; f(): number { return 2; } }
function ff_117<T extends Box_117<string>>(m: NonNullable<T> | Thd_117<number>): string { return `${m.f()}`; }
function form117(): string { return ff_117(new Box_117("a")) + ff_117(new Thd_117<number>()); }
class Box_118<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_118 { v = 9; f = (): number => 3; }
class Thd_118<V> { v: V | null = null; f(): number { return 2; } }
function ff_118<T extends Box_118<string>>(m: NoInfer<T> | Thd_118<number>): string { return `${m.f()}`; }
function form118(): string { return ff_118(new Box_118("a")) + ff_118(new Thd_118<number>()); }
class Box_119<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_119 { v = 9; f = (): number => 3; }
class Thd_119<V> { v: V | null = null; f(): number { return 2; } }
function ff_119<T extends Box_119<string>>(m: Readonly<T> | Thd_119<number>): string { return `${m.f()}`; }
function form119(): string { return ff_119(new Box_119("a")) + ff_119(new Thd_119<number>()); }
class Box_120<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_120 { v = 9; f = (): number => 3; }
class Thd_120<V> { v: V | null = null; f(): number { return 2; } }
function ff_120<T extends Box_120<string>>(m: T["f"] extends string ? never : T | Thd_120<number>): string { return "a"; }
function form120(): string { return ff_120(new Box_120("a")) + ff_120(new Thd_120<number>()); }
class Box_121<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_121 { v = 9; f = (): number => 3; }
class Thd_121<V> { v: V | null = null; f(): number { return 2; } }
function ff_121<T extends Box_121<string>>(m: NoInfer<T> | Oth_121): string { if (m instanceof Box_121) { return `B${m.v}`; } return `${m.v}`; }
function form121(): string { return ff_121<Box_121<string>>(new Box_121("a")); }
class Box_122<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_122 { v = 9; f = (): number => 3; }
class Thd_122<V> { v: V | null = null; f(): number { return 2; } }
function ff_122<T extends Box_122<string>>(m: NoInfer<T> | Oth_122): string { if (m instanceof Oth_122) { return `B${m.v}`; } return `${m.v}`; }
function form122(): string { return ff_122<Box_122<string>>(new Box_122("a")); }
class Box_123<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_123 { v = 9; f = (): number => 3; }
class Thd_123<V> { v: V | null = null; f(): number { return 2; } }
function ff_123<T extends Box_123<string>>(m: NoInfer<T> | Oth_123): string { if (m instanceof Box_123) { return `B`; } return `${m.v}`; }
function form123(): string { return ff_123<Box_123<string>>(new Box_123("a")); }
class Box_124<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_124 { v = 9; f = (): number => 3; }
class Thd_124<V> { v: V | null = null; f(): number { return 2; } }
function ff_124<T extends Box_124<string>>(m: NoInfer<T> | Oth_124): string { if (m instanceof Box_124) { return `${m.v}`; } return ``; }
function form124(): string { return ff_124<Box_124<string>>(new Box_124("a")); }
class Box_125<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; }
class Oth_125 { v = 9; f = (): number => 3; }
class Thd_125<V> { v: V | null = null; f(): number { return 2; } }
function ff_125<T extends Box_125<string>>(m: (T & {}) | Oth_125): string { if (m instanceof Box_125) { return `B${m.v}`; } return `${m.v}`; }
function form125(): string { return ff_125<Box_125<string>>(new Box_125("a")); }
class Box_126<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; m(): V { return this.v; } }
class Thd_126<V> { v: V | null = null; f(): number { return 2; } m(): number { return 3; } }
function ff_126<T extends Thd_126<number>, U extends Box_126<string>>(m: (T & {}) | (U & {})): string { return `${m.f()}`; }
function form126(): string { return ff_126(new Box_126("a")) + ff_126(new Thd_126<number>()); }
class Box_127<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; m(): V { return this.v; } }
class Thd_127<V> { v: V | null = null; f(): number { return 2; } m(): number { return 3; } }
function ff_127<T extends Thd_127<number>, U extends Box_127<string>>(m: NonNullable<T> | NonNullable<U>): string { return `${m.f()}`; }
function form127(): string { return ff_127(new Box_127("a")) + ff_127(new Thd_127<number>()); }
class Box_128<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; m(): V { return this.v; } }
class Thd_128<V> { v: V | null = null; f(): number { return 2; } m(): number { return 3; } }
function ff_128<T extends Thd_128<number>, U extends Box_128<string>>(m: NoInfer<T> | NoInfer<U>): string { return `${m.f()}`; }
function form128(): string { return ff_128(new Box_128("a")) + ff_128(new Thd_128<number>()); }
class Box_129<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; m(): V { return this.v; } }
class Thd_129<V> { v: V | null = null; f(): number { return 2; } m(): number { return 3; } }
function ff_129<T extends Thd_129<number>, U extends Box_129<string>>(m: (T & {}) | (U & {})): string { return `${m.v}`; }
function form129(): string { return ff_129(new Box_129("a")) + ff_129(new Thd_129<number>()); }
class Box_130<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; m(): V { return this.v; } }
class Thd_130<V> { v: V | null = null; f(): number { return 2; } m(): number { return 3; } }
function ff_130<T extends Thd_130<number>, U extends Box_130<string>>(m: (T & {}) | (U & {})): string { return `${m.m()}`; }
function form130(): string { return ff_130(new Box_130("a")) + ff_130(new Thd_130<number>()); }
class Box_131<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; m(): V { return this.v; } }
class Thd_131<V> { v: V | null = null; f(): number { return 2; } m(): number { return 3; } }
function ff_131<T extends Thd_131<number>, U extends Box_131<string>>(m: T | U): string { return `${m.f()}`; }
function form131(): string { return ff_131(new Box_131("a")) + ff_131(new Thd_131<number>()); }
class Box_132<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; m(): V { return this.v; } }
class Thd_132<V> { v: V | null = null; f(): number { return 2; } m(): number { return 3; } }
function ff_132<T extends Box_132<string>, U extends Thd_132<number>>(m: (T & {}) | (U & {})): string { return `${m.f()}`; }
function form132(): string { return ff_132(new Box_132("a")) + ff_132(new Thd_132<number>()); }
class Box_133<V> { v: V; constructor(v: V) { this.v = v; } f = (): V => this.v; m(): V { return this.v; } }
class Thd_133<V> { v: V | null = null; f(): number { return 2; } m(): number { return 3; } }
class A_133 { 0(): number { return 1; } }
class B_133 { 0 = (): number => 2; }
function g_133<T extends A_133, U extends B_133>(m: (T & {}) | (U & {})): number { return m[0](); }
function form133(): string { return `${g_133(new A_133())}${g_133(new B_133())}`; }
interface I_134 { v: number; k?: string }
class Box_134<V> { constructor(readonly v: V) {} }
function f_134<T extends I_134>(m: (T & {}) | Box_134<string>): string { return `${m.v}`; }
function form134(): string { return f_134({ v: 1 }) + f_134(new Box_134("a")); }
function f_135<F extends () => { v: number; w?: string }>(f: F, r: ReturnType<F>, q: ReturnType<F> | null): string { r.v = 3; return `${r.v}${r.w ?? "-"}${q?.v}${r["v"]}`; }
function g_135<F extends () => { v: number; w?: string }>(f: F): string { const { v, w = "d" } = f(); return `${v}${w}${f().v}`; }
function form135(): string { const p = (): { v: number; w?: string } => ({ v: 1 }); return f_135(p, { v: 2 }, { v: 4 }) + g_135(p); }
class Box_136<V> { constructor(readonly v: V) {} m(): V { return this.v; } }
function f_136<F extends () => Box_136<number>>(f: F, r: ReturnType<F> | Box_136<string>): string { return `${r.v}${r.m()}`; }
function form136(): string { return f_136((): Box_136<number> => new Box_136(1), new Box_136("s")); }
type Q_137<T> = number extends T ? (n: number) => string : never;
type R_137<T> = number extends T ? (cb: (n: number) => void) => void : never;
function f_137<T>(arg: Q_137<T>): string { return arg(10); }
function g_137<T>(arg: R_137<T>): string { let s = ""; arg((a) => { s = `${a}`; }); return s; }
function h_137<T>(arg: Q_137<T> | null): string { return arg?.(4) ?? "n"; }
function form137(): string { return f_137<number>((m) => m.toFixed()) + f_137<string | number>((m) => m.toFixed()) + g_137<number>((m) => m(42)) + h_137<number>(null) + h_137<number>((m) => `${m}`); }
class P_138<T> { constructor(readonly f: T extends string ? never : (n: number) => T) {} m(): unknown { return this.f(3); } }
function form138(): string { return `${new P_138<number>((n: number): number => n + 1).m()}`; }
function f_139<F extends () => () => number>(f: F, r: ReturnType<F>): number { return r() + f()(); }
function form139(): string { return `${f_139((): (() => number) => () => 1, () => 4)}`; }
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
    form91(),
    form92(),
    form93(),
    form94(),
    form95(),
    form96(),
    form97(),
    form98(),
    form99(),
    form100(),
    form101(),
    form102(),
    form103(),
    form104(),
    form105(),
    form106(),
    form107(),
    form108(),
    form109(),
    form110(),
    form111(),
    form112(),
    form113(),
    form114(),
    form115(),
    form116(),
    form117(),
    form118(),
    form119(),
    form120(),
    form121(),
    form122(),
    form123(),
    form124(),
    form125(),
    form126(),
    form127(),
    form128(),
    form129(),
    form130(),
    form131(),
    form132(),
    form133(),
    form134(),
    form135(),
    form136(),
    form137(),
    form138(),
    form139(),
  ].join("; ");
}
