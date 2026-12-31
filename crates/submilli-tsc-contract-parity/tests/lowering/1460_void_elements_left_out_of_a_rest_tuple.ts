// result: 0; 0,1,2; 013; 0undefinedundefined,1undefinedundefined,2undefined3; undefinedundefined,undefinedundefined,undefined3; a.1,b.undefined.2; 0[4]; 0undefined[],1undefined[null]; true; true; 1undefined04undefined0undefinedundefinedundefinedundefined1undefined15undefined4undefinedundefinedundefined; undefined2
// console: 0
// A call that leaves out the `void` elements of a rest tuple (I-584, D-1846,
// INT-460): the tuple holds what the call writes; a parameter `void` only at
// the instance is passed `undefined`.
function f_1<U extends unknown[]>(...args: [void, ...U]): number { return args.length; }
function form1(): number { return f_1(); }
function g_2(...args: [void, number?]): number { return args.length; }
function form2(): string { return `${g_2()},${g_2(undefined)},${g_2(undefined, 3)}`; }
function f_3<U extends unknown[]>(...args: [void, ...U]): number { return args.length; }
function form3(): string { return `${f_3()}${f_3(undefined)}${f_3(undefined, 1, 2)}`; }
function g_4(...args: [void, number?]): string { return `${args.length}${args[0]}${args[1]}`; }
function form4(): string { return `${g_4()},${g_4(undefined)},${g_4(undefined, 3)}`; }
function g_5(...args: [void, number?]): string { const [a, b] = args; return `${a}${b}`; }
function form5(): string { return `${g_5()},${g_5(undefined)},${g_5(undefined, 3)}`; }
function g_6(...args: [string, void]): string { let s = ""; for (const a of args) { s += `${a}.`; } return s + args.length; }
function form6(): string { return `${g_6("a")},${g_6("b", undefined)}`; }
const h_7: (...args: [void, number?]) => number = (...a) => a.length;
class K_7 { m(...args: [number, void]): string { return JSON.stringify(args); } constructor(...a: [void]) { console.log(a.length); } }
function form7(): string { return `${h_7()}${new K_7().m(4)}`; }
function g_8(x: number, ...args: [void, void]): string { return `${args.length}${args[1]}${JSON.stringify([...args])}`; }
function form8(): string { return `${g_8(1)},${g_8(1, undefined)}`; }
class Box_9<T> { put(a: number, b: T): boolean { return b === undefined; } }
function form9(): string { return `${new Box_9<void>().put(2)}`; }
class D_10<X> { settled: boolean = false; constructor(ex: (resolve: (value: X) => void) => void) { ex((_v: X) => { this.settled = true; }); } }
function form10(): string { return `${new D_10<void>(resolve => resolve()).settled}`; }
class Box_11<T> { v?: T; put(a: number, b: T, ...r: number[]): string { return `${a}${b}${r.length}`; } two(a: T, b: T): string { return `${a}${b}`; } }
interface I_11<T> { m(a: number, x: T): string }
function mk_11<T>(): I_11<T> { return { m(a: number, x: T): string { return `${a}${x}`; } }; }
function form11(): string { const b = new Box_11<void>(); const t: [number] = [4]; const w = (b as Box_11<void>).two(); return `${b.put(1)}${b.put(...t)}${b.two()}${b.two(undefined)}${b.put(1, undefined, 3)}${mk_11<void>().m(5)}${mk_11<void>().m(...t)}${w}`; }
interface S_12<T> { set(v: T): void; get(): T | undefined }
class Sig_12<T> implements S_12<T> { x: T | undefined = undefined; n = 0; set(v: T): void { this.x = v; this.n += arguments__12(v); } get(): T | undefined { return this.x; } }
function arguments__12(v: unknown): number { return v === undefined ? 1 : 2; }
class Sub_12 extends Sig_12<void> { go(): string { this.set(); super.set(); return `${this.n}`; } }
function form12(): string { const s: S_12<void> = new Sig_12<void>(); s.set(); const o = s as S_12<void> | undefined; o?.set(); const u: Sig_12<void> | S_12<void> = s; u.set(); return `${s.get()}${new Sub_12().go()}`; }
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
  ].join("; ");
}
