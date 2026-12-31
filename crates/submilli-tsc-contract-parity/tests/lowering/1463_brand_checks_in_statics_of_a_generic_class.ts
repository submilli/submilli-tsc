// result: qqqqtrue 3333true none; q none; q; 4 0true; true; q none; true; 1; 30; 01; 13301true3; 42; 3,0,true,4; 4342s3s452{}; 342r5s6
// console: 4
// A read narrowed by a brand check in a static member of a generic class
// (I-643, D-1847), a class's field of an interface of static dispatch called
// (I-617), and an accessor `lastIndex` of a subclass of `RegExp`, which no
// read of an instance's own `lastIndex` reaches (I-629, INT-460).
class Box_1<T extends number | string> { #v: T; k: T; constructor(v: T) { this.#v = v; this.k = v; } get g(): T { return this.#v; } m(): T { return this.k; }
static peek(o: object): string { if (#v in o) { const b = o; return `${b.#v}${b.k}${b.g}${b.m()}${o instanceof Box_1}`; } return "none"; } }
function form1(): string { return `${Box_1.peek(new Box_1("q"))} ${Box_1.peek(new Box_1(3))} ${Box_1.peek({})}`; }
class Box_2<T> { #v: T; constructor(v: T) { this.#v = v; } static set(o: object, x: number): string { if (#v in o) { const { k } = { k: o }; return `${k.#v}`; } return "none"; } }
function form2(): string { return `${Box_2.set(new Box_2("q"), 3)} ${Box_2.set({}, 2)}`; }
class Box_3<T> { #v: T; constructor(v: T) { this.#v = v; } peek(o: object): string { return #v in o ? `${o.#v}` : "none"; } static { const q: object = new Box_3(4); if (#v in q) { console.log(`${q.#v}`); } } }
function form3(): string { return `${new Box_3(1).peek(new Box_3("q"))}`; }
class Box_4<T extends { a: number }> { #v: T; constructor(v: T) { this.#v = v; } static peek(o: object): number { return #v in o ? o.#v.a : 0; } static same(o: object, p: object): boolean { return #v in o && #v in p && o.#v === p.#v; } }
function form4(): string { const b = new Box_4({ a: 4, b: 1 }); return `${Box_4.peek(b)} ${Box_4.peek({})}${Box_4.same(b, b)}`; }
class Box_5<T> { #v: T; constructor(v: T) { this.#v = v; } static upd(o: object): unknown { if (#v in o) { return o; } return null; } }
function form5(): string { return `${Box_5.upd(new Box_5(1)) !== null}`; }
class Box_6<T> { #v: T; constructor(v: T) { this.#v = v; } static peek(o: object): unknown { return #v in o ? o.#v : "none"; } }
function form6(): string { return `${Box_6.peek(new Box_6("q"))} ${Box_6.peek({})}`; }
class M_7 { boolSlot: BooleanConstructor = Boolean; }
function form7(): boolean { return new M_7().boolSlot("yes"); }
class G_8 extends RegExp { get lastIndex(): number { return 42; } set lastIndex(n: number) {} }
function form8(): string { const g = new G_8("a", "g"); g.test("aa"); return `${g.lastIndex}`; }
class R_9 extends RegExp { set lastIndex(v: number) {} }
function form9(): string { const r = new R_9("a", "g"); r.lastIndex = 3; const x = r.lastIndex; r.exec("a"); return `${x}${r.lastIndex}`; }
class R_10 extends RegExp { get lastIndex(): number { return 42; } set lastIndex(v: number) {} }
function form10(): string { const r = new R_10("a", "g"); r.lastIndex = 0; const x = r.lastIndex; r.exec("a"); return `${x}${r.lastIndex}`; }
class R_11 extends RegExp { get lastIndex(): number { return 42; } set lastIndex(v: number) {} get other(): number { return this.lastIndex; } }
class S_11 extends R_11 { bump(): number { this.lastIndex += 2; return this.lastIndex; } }
abstract class A_11 extends RegExp { abstract set lastIndex(v: number); }
class B_11 extends A_11 { set lastIndex(v: number) { throw new Error("x"); } }
function form11(): string { const r = new S_11("a", "g"); r.test("aa"); const b = new B_11("a", "g"); b.lastIndex = 5; b.test("a"); const x: RegExp = r; const { lastIndex } = r; return `${r.other}${r.bump()}${x.lastIndex}${b.lastIndex}${lastIndex}${"lastIndex" in r}${r["lastIndex"]}`; }
class R_12 extends RegExp { get lastIndex(): number { return 42; } set lastIndex(v: number) {} }
class S_12 extends R_12 { t(): number { return super.lastIndex; } }
function form12(): string { return `${new S_12("a").t()}`; }
class R_13 extends RegExp {
  get lastIndex(): number { return 4; }
  set lastIndex(v: number) {}
}
class S_13 extends R_13 { set lastIndex(v: number) {} }
class T_13 extends S_13 { get lastIndex(): number { return 9; } set lastIndex(v: number) {} }
function form13(): string { const s = new S_13("a", "g"); s.lastIndex = 3; const a = s.lastIndex; const t = new T_13("a"); return `${a},${t.lastIndex},${s.test("aaaaa")},${s.lastIndex}`; }
class R_14 extends RegExp { get lastIndex(): number { return 42; } set lastIndex(v: number) { log_14 += `s${v}`; } }
let log_14 = "";
class S_14 extends R_14 { t(): number { return super.lastIndex + 1; } u(): void { super.lastIndex = 3; super["lastIndex"] += 3; } get g(): number { return super["lastIndex"]; } }
function form14(): string { const s = new S_14("a", "g"); s.u(); s.test("ba"); return `${s.t()}${s.g}${log_14}${s.lastIndex}${JSON.stringify(s)}${Object.keys(s)}`; }
class R_15 extends RegExp { get lastIndex(): number { return 4; } set lastIndex(v: number) { out_15 += `r${v}`; } }
let out_15 = "";
class S_15 extends R_15 { set lastIndex(v: number) { out_15 += `s${v}`; } w(): void { super.lastIndex = 5; } r(): number { return super.lastIndex; } }
class T_15 extends S_15 { get lastIndex(): number { return 9; } set lastIndex(v: number) { super.lastIndex = v; } u(): void { super.lastIndex = 6; } }
function form15(): string { const s = new S_15("a", "g"); s.lastIndex = 3; s.w(); const t = new T_15("a"); t.u(); t.lastIndex = 2; return `${s.lastIndex}${s.r()}${t.lastIndex}${out_15}`; }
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
  ].join("; ");
}
