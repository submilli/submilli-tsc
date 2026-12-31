// result: 1keep2null; 3; 4; 4; 4; 3; 333; 3; 2; 2; 2; z1,abz3,1p1-,3,5,8,qrz3,kqrz4,2q2-; 1b2,2c2,d1,3u2,1undefined1,1z2; 2,5,a,2,o,2,1; 3,pq,3,2,a!,ab; 3,pq,3,2; 3,2,a,3,2,2,5,0,4; 2; 2,1,2,1,2; 34,27,3,qq45; a!,b!; a,b1truea1abc2a; ab; 3; 12; 6; qq; a,ba,b; 2ab; a,b; 01a,b["a","b"]a,b; aba,b1; 1; 2; undefined; 3-1-2; 6; 3; undefined; 7,1true; 1+b1b
// A rest parameter written through more than one variadic alias (I-1884) or of
// an interface over an array or a tuple (I-1974, D-1849), and a spread of a
// union whose members make one object type (I-1351, INT-460).
function f_1(c: boolean): string { const v: { k: number } | { k: number; m: string | null } = c ? { k: 1 } : { k: 2, m: null }; const o = { m: "keep" as string | null, ...v }; return `${o.k}${o.m}`; }
function form1(): string { return f_1(true) + f_1(false); }
type V_2<A extends readonly unknown[]> = [string, ...A]; type W_2<A extends readonly unknown[]> = V_2<A>;
function f_2<A extends readonly unknown[]>(...a: W_2<A>): number { return a.length; }
function form2(): number { const xs = [1, 2]; return f_2("b", ...xs); }
type N_3<A extends readonly unknown[]> = [0, ...A];
function f_3<A extends readonly unknown[]>(...a: N_3<N_3<A>>): number { return a.length; }
function form3(): number { const xs = [1, 2]; return f_3(0, 0, ...xs); }
type V_4<A extends readonly unknown[]> = [string, ...A];
function f_4<A extends readonly unknown[]>(...a: [boolean, ...V_4<A>]): number { return a.length; }
function form4(): number { const xs = [1, 2]; return f_4(true, "b", ...xs); }
type V_5<A extends readonly unknown[]> = [string, ...A];
function f_5<A extends readonly unknown[]>(...a: V_5<[boolean, ...A]>): number { return a.length; }
function form5(): number { const xs = [1, 2]; return f_5("b", true, ...xs); }
type V_6<A extends readonly unknown[]> = [string, ...A]; type W_6<A extends readonly unknown[]> = V_6<A>; type X_6<A extends readonly unknown[]> = readonly [...W_6<A>];
function f_6<A extends readonly unknown[]>(...a: X_6<A>): number { return a.length; }
function form6(): number { const xs = [1, 2]; return f_6("b", ...xs); }
type V_7<A extends readonly unknown[]> = [string, ...A]; type W_7<A extends readonly unknown[]> = V_7<A>;
class K_7 { m<A extends readonly unknown[]>(...a: W_7<A>): number { return a.length; } }
interface I_7 { <A extends readonly unknown[]>(...a: W_7<A>): number; }
class C_7<A extends readonly unknown[]> { n: number; constructor(...a: W_7<A>) { this.n = a.length; } }
function form7(): string { const xs = [1, 2]; const i: I_7 = (...a) => a.length; return `${new K_7().m("b", ...xs)}${i("b", ...xs)}${new C_7("b", ...xs).n}`; }
type V_8<A extends readonly unknown[]> = [string, ...A]; type W_8<A extends readonly unknown[], B extends readonly unknown[]> = V_8<B>;
function f_8<A extends readonly unknown[]>(...a: W_8<A, A>): number { return a.length; }
function form8(): number { const xs = [1, 2]; return f_8("b", ...xs); }
interface L_9<T> extends Array<T> {}
function f_9(...x: L_9<string>): number { return x.length; }
function form9(): number { return f_9("a", "b"); }
type Tup_10 = [number, string]; interface T_10 extends Tup_10 {}
function f_10(...x: T_10): number { return x.length; }
function form10(): number { return f_10(1, "b"); }
interface L_11<T> extends ReadonlyArray<T> {}
function f_11(...x: L_11<string>): number { return x.length; }
function form11(): number { return f_11("a", "b"); }
interface L_12<T> extends Array<T> {}
interface M_12 extends L_12<string> { tag?: number }
function f_12(...x: L_12<string>): string { x.push("z"); let s = ""; for (let i = 0; i < x.length; i++) { s += x[i]; } return `${s}${x.length}`; }
function g_12(a: number, ...x: M_12): string { return `${a}${x[0]}${x.length}${x.tag ?? "-"}`; }
class C_12 { m(...x: L_12<number>): number { return x.length; } static s(...x: L_12<number>): number { return x[1]; } }
const h_12 = (...x: L_12<number>): number => x[0] + x.length;
const xs_12 = ["q", "r"];
function form12(): string { return [f_12(), f_12("a", "b"), g_12(1, "p"), new C_12().m(1, 2, 3), C_12.s(4, 5), h_12(7), f_12(...xs_12), f_12("k", ...xs_12), g_12(2, ...xs_12)].join(); }
type Tup_13 = [number, string]; interface T_13 extends Tup_13 {}
function f_13(...x: T_13): string { return `${x[0]}${x[1]}${x.length}`; }
function o_13(...x: O_13): string { return `${x[0]}${x[1]}${x.length}`; }
type Opt_13 = [number, string?]; interface O_13 extends Opt_13 {}
const h_13: (a: number, b: string) => string = f_13;
const k_13 = (...x: T_13): string => `${x[1]}${x[0]}`;
const t_13: Tup_13 = [3, "u"];
function form13(): string { return [f_13(1, "b"), h_13(2, "c"), k_13(1, "d"), f_13(...t_13), o_13(1), o_13(1, "z")].join(); }
interface L_14<T> extends ReadonlyArray<T> {}
function f_14(...x: L_14<string>): number { return x.length; }
function g_14<T>(...x: L_14<T>): T { return x[0]; }
function r_14(...x: L_14<string>): L_14<string> { return x; }
function p_14(...x: L_14<string>): string[] { return [...x]; }
function c_14(...x: L_14<string>): () => string { return () => x[0]; }
function u_14(...x: L_14<string> | [number]): number { return x.length; }
function form14(): string { return [f_14("a", "b"), g_14(5, 6), r_14("a")[0], p_14("m", "n").length, c_14("o")(), u_14("a", "b"), u_14(4)].join(); }
interface L_15<T> extends Array<T> {}
function f_15(...x: L_15<string>): number { x = ["1", "2", "3"]; return x.length; }
function g_15(...[a, b]: L_15<string>): string { return `${a}${b}`; }
function d_15(...x: L_15<string>): string { return x.map((v) => v + "!").join(""); }
function i_15(...x: L_15<string>): string { let s = ""; for (const v of x) { s += v; } return s; }
type F_15 = (...x: L_15<string>) => number;
function call_15(h: F_15): number { return h("a", "b"); }
function form15(): string { return [f_15("a"), g_15("p", "q"), call_15(f_15), call_15((...y) => y.length), d_15("a"), i_15("a", "b")].join(); }
interface L_16<T> extends Array<T> {}
function f_16(...x: L_16<string>): number { x = ["1", "2", "3"]; return x.length; }
function g_16(...[a, b]: L_16<string>): string { return `${a}${b}`; }
type F_16 = (...x: L_16<string>) => number;
function call_16(h: F_16): number { return h("a", "b"); }
function form16(): string { return [f_16("a"), g_16("p", "q"), call_16(f_16), call_16((...y) => y.length)].join(); }
interface L_17<T> extends Array<T> {}
interface P_17<A> extends Pair_17<A> {}
type Pair_17<A> = [A, number];
function gen_17<T>(...x: L_17<T> | [T, string]): number { return x.length; }
function pair_17<A>(...x: P_17<A>): A { return x[0]; }
class G_17<T> { items: T[] = []; add(...x: L_17<T>): number { for (let i = 0; i < x.length; i++) this.items.push(x[i]); return this.items.length; } constructor(...x: L_17<T>) { this.items = [...x]; } }
abstract class Ab_17 { abstract m(...x: L_17<number>): number; }
class Im_17 extends Ab_17 { m(...x: L_17<number>): number { return x.length * 2; } }
interface Call_17 { (...x: L_17<string>): number }
const c_17: Call_17 = (...x) => x.length;
function outer_17(...x: L_17<number>): number { function inner(...y: L_17<number>): number { return y.length + x.length; } return inner(...x, 1); }
function opt_17(cb?: (...x: L_17<number>) => number): number { return cb ? cb(1, 2) : 0; }
function form17(): string { const a: Ab_17 = new Im_17(); return [gen_17(1, 2, 3), gen_17(1, "s"), pair_17("a", 1), new G_17(1, 2).add(3), a.m(1), c_17("x", "y"), outer_17(1, 2), opt_17(), opt_17((...z) => z.length + z[1])].join(); }
interface L_18<T> extends Array<T> {}
interface Call_18 { (...x: L_18<string>): number }
const c_18: Call_18 = (...x) => x.length;
function form18(): string { return [c_18("x", "y")].join(); }
interface L_19<T> extends Array<T> {}
interface P_19 { m(...x: L_19<string>): number }
type Q_19 = { m(...x: L_19<string>): number; f: (...x: L_19<string>) => number };
class I_19 implements P_19 { m(...x: L_19<string>): number { return x.length; } }
function form19(): string { const p: P_19 = new I_19(); const q: Q_19 = { m(...x) { return x.length; }, f: (...x) => x.length + 1 }; const z: { z: Q_19 } = { z: q }; return [p.m("a", "b"), q.m("a"), q.f("a"), z.z.f(), z.z.m("t", "u")].join(); }
type V_20<A extends readonly unknown[]> = [string, ...A];
type W_20<A extends readonly unknown[]> = V_20<A>;
function f_20<A extends readonly unknown[]>(...a: W_20<A>): number { return a.length * 10 + (a[1] as number); }
class K_20<A extends readonly unknown[]> { n: number; constructor(...a: W_20<A>) { this.n = a.length; } }
class C_20 { m<A extends readonly unknown[]>(...a: W_20<A>): string { let s = a[0]; for (const x of a) s += String(x); return s; } }
function form20(): string { const xs = [4, 5]; return f_20<number[]>("b", ...xs) + "," + f_20<[number]>("b", 7) + "," + new K_20<number[]>("b", ...xs).n + "," + new C_20().m<number[]>("q", ...xs); }
interface L_21<T> extends Array<T> {}
function f_21(...x: L_21<string>): string { return x.map(a => a + "!").join(); }
function form21(): string { return `${f_21("a","b")}`; }
interface L_22<T> extends Array<T> {}
function f_22(...x: L_22<string>): string { return x.join() + x.slice(1).length + x.includes("a") + x.at(0) + x.indexOf("b") + x.concat(["c"]).join("") + x.length + x[0]; }
function form22(): string { return `${f_22("a","b")}`; }
interface L_23<T> extends Array<T> {}
function f_23(...x: L_23<string>): string { let r = ""; for (const a of x) { r += a; } return r; }
function form23(): string { return `${f_23("a","b")}`; }
interface L_24<T> extends Array<T> {}
function f_24(...x: L_24<string>): number { x.push("z"); return x.length; }
function form24(): string { return `${f_24("a","b")}`; }
interface L_25<T> extends Array<T> {}
function f_25<T>(...x: L_25<T>): number { let n = 0; x.forEach((v) => { n++; }); for (const [i, v] of x.entries()) { n += i; } return n + [...x].length + [...x.keys()].length; }
function form25(): string { return `${f_25(3,1,2)}`; }
interface L_26<T> extends Array<T> {}
function g_26(v: L_26<string>): number { return v.length; }
function f_26(...x: L_26<string>): number { const y = x; const z = { x }; return g_26(x) + y.length + z.x.length; }
function form26(): string { return `${f_26("a","b")}`; }
interface L_27<T> extends Array<T> {}
function f_27(...x: L_27<string>): string { x = ["q"]; const g = () => x.join("+"); return g() + x.join("-"); }
function form27(): string { return `${f_27("a","b")}`; }
interface L_28<T> extends Array<T> {}
class C_28 { m(...x: L_28<string>): string { return x.map((a) => a).join() + x?.join(); } }
function form28(): string { return `${new C_28().m("a","b")}`; }
interface L_29<T> extends Array<T> {}
function f_29(...x: L_29<string>): string { const { length } = x; const [a, ...r] = x; return `${length}${a}${r}`; }
function form29(): string { return `${f_29("a","b")}`; }
interface L_30<T> extends Array<T> {}
function f_30(...x: L_30<string>): string { if (Array.isArray(x)) { return x.join(); } return "n"; }
function form30(): string { return `${f_30("a","b")}`; }
interface L_31<T> extends Array<T> {}
function f_31(...x: L_31<string>): string { let r = ""; for (const k in x) { r += k; } switch (x.length) { case 2: r += x.join(); } return r + JSON.stringify(x) + x.toString(); }
function form31(): string { return `${f_31("a","b")}`; }
interface R_32 extends ReadonlyArray<string> {}
function f_32(...x: R_32): string { let r = ""; for (const v of x) r += v; return r + x.join() + x.filter((v) => v > "a").length; }
function form32(): string { return `${f_32("a","b")}`; }
interface L_33<T> extends Array<T> { tag?: string }
function f_33(...x: L_33<number>): string { x.sort((a, b) => a - b); return `${x[0]}`; }
function form33(): string { return f_33(3,1,2); }
interface L_34<T> extends Array<T> { tag?: string }
function f_34(...x: L_34<number>): string { x.reverse(); return `${x[0]}`; }
function form34(): string { return f_34(3,1,2); }
interface L_35<T> extends Array<T> { tag?: string }
function f_35(...x: L_35<number>): string { return `${x.tag}`; }
function form35(): string { return f_35(3,1,2); }
interface L_36<T> extends Array<T> { tag?: string }
function f_36(...x: L_36<number>): string { return x["join"]("-"); }
function form36(): string { return f_36(3,1,2); }
interface L_37<T> extends Array<T> { tag?: string }
function f_37(...x: L_37<number>): string { return `${(x).reduce((a, b) => a + b, 0)}`; }
function form37(): string { return f_37(3,1,2); }
interface L_38<T> extends Array<T> { tag?: string }
function f_38(...x: L_38<number>): string { const k: 0 | "length" = 0 as 0 | "length"; return `${x[k]}`; }
function form38(): string { return f_38(3,1,2); }
interface L_39<T> extends Array<T> { tag?: string }
function f_39(...x: L_39<number>): string { const k = "tag" as "tag" | "length"; return `${x[k]}`; }
function form39(): string { return f_39(3,1,2); }
interface L_40<T> extends Array<T> { tag?: string }
function f_40(...x: L_40<number>): string { let i = 0; x[i++] = 5; x[0] += 2; x.length = 2; return x.join() + (0 in x); }
function form40(): string { return f_40(3,1,2); }
type Tup_41 = [number, string];
function f_41(...x: Tup_41): string { let r = ""; for (const a of x) { r += a; } return x.join("+") + r; }
function form41(): string { return f_41(1, "b"); }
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
  ].join("; ");
}
