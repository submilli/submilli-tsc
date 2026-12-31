// result: 0
// A cast of a value whose type says nothing of its members, to a type of
// optional ones (INT-491, D-1892, the operator's O-40, row `checked-as`):
// TypeScript's assignability takes it (`object`, `{}`, `Object`, a type
// parameter bounded by one, an index signature of `unknown`), and proves
// nothing of the value, so the cast is tested as the same cast of an
// `unknown` is. A value of the type passes, and one of another type throws a
// catchable `TypeError`; JavaScript runs the cast as nothing.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function throws(run: () => unknown): boolean {
  try {
    run();
    return false;
  } catch (error) {
    return error instanceof TypeError;
  }
}
type Options = { limit?: number; sort?: string };
type Nested = { items: { s?: string }[]; by?: Options };
interface Chain { v?: number; next?: Chain }
interface Empty {}
class Blank {}
class Named extends Blank { s = 7; }
type Weak = { s?: string };
type Box<T> = { readonly v: T };

function ofObject(v: object): Weak { return v as Weak; }
function ofEmpty(v: {}): Weak { return v as Weak; }
function ofGlobalObject(v: Object): Weak { return v as Weak; }
function ofInterface(v: Empty): Weak { return v as Weak; }
function ofClass(v: Blank): Weak { return v as Weak; }
function ofBounded<T extends object>(v: T): Weak { return v as Weak; }
function ofBoundedByEmpty<T extends {}>(v: T): Weak { return v as Weak; }
function ofPresent<T>(v: T & {}): Weak { return v as Weak; }
function ofRecord(v: Record<string, unknown>): Weak { return v as Weak; }
function ofNumbers(v: Record<string, number>): Weak { return v as Weak; }
function ofTexts(v: Record<string, string>): Weak { return v as Weak; }
function ofUnion(v: object | Weak): Weak { return v as Weak; }
function ofRest({ a, ...rest }: { a: number }): Weak { return rest as Weak; }
function ofCopy(v: object): Weak { return { ...v } as Weak; }
function ofEither(v: {}): Weak { return (v || {}) as Weak; }
function ofAnElement(v: {}): Weak { return ([{}, v] as Weak[])[1]; }
function ofAMember(v: {}): Weak { return ({ m: v || {} } as { m: Weak }).m; }
function ofAVariable(v: {}, c: boolean): Weak {
  let x;
  if (c) {
    x = v;
  } else {
    x = {};
  }
  return x as Weak;
}
function ofIndexes(v: { readonly [index: number]: unknown }): Weak { return v as Weak; }
function ofAKey(key: string, value: unknown): Weak { return { [key]: value } as Weak; }
function ofAChosenMember(v: {}, c: boolean): Weak { return ((c ? { m: {} } : { m: v }) as { m: Weak }).m; }
function ofAListedMember(v: {}): Weak { return ([{ m: {} }, { m: v }] as { m: Weak }[])[1].m; }
function ofAListedList(v: {}): Weak { return ([[{}], [v]] as Weak[][])[1][0]; }
function ofASpreadMember(v: { m?: {} }): Weak { return ({ m: {}, ...v } as { m: Weak }).m; }
function ofChoice(v: object, c: boolean): Weak { return (c ? {} : v) as Weak; }

function toPartial(v: object): Partial<{ s: string }> { return v as Partial<{ s: string }>; }
function toBoth(v: object): Options & Weak { return v as Options & Weak; }
function toRecord(v: {}): Record<string, number> { return v as Record<string, number>; }
function toChain(v: object): Chain { return v as Chain; }

function ofMember(v: { items: object[]; by?: object }): Nested { return v as Nested; }
function ofMap(v: Map<string, object>): Map<string, Weak> { return v as Map<string, Weak>; }
function ofBox(v: Box<object>): Box<Weak> { return v as Box<Weak>; }

function main(): number {
  const parsed: unknown = JSON.parse("{\"s\":7}");
  let caught = "";
  if (typeof parsed === "object" && parsed !== null) {
    try {
      const e = parsed as { s?: string };
      caught = typeof e.s;
    } catch (error) {
      caught = (error as Error).name;
    }
  }
  check(caught === "TypeError", 1);

  const wrong = { s: 7 };
  const right = { s: "x" };
  const other = { t: 7 };
  // (Called by name: a value that a function's type passes on is tested there.)
  check(ofObject(right).s === "x" && ofObject({}).s === undefined, 10);
  check(throws(() => ofObject(wrong)), 40);
  check(ofEmpty(right).s === "x" && ofEmpty({}).s === undefined, 11);
  check(throws(() => ofEmpty(wrong)), 41);
  check(ofGlobalObject(right).s === "x" && ofGlobalObject({}).s === undefined, 12);
  check(throws(() => ofGlobalObject(wrong)), 42);
  check(ofInterface(right).s === "x" && ofInterface({}).s === undefined, 13);
  check(throws(() => ofInterface(wrong)), 43);
  check(ofBounded(right).s === "x" && ofBounded({}).s === undefined, 14);
  check(throws(() => ofBounded(wrong)), 44);
  check(ofBoundedByEmpty(right).s === "x" && ofBoundedByEmpty({}).s === undefined, 15);
  check(throws(() => ofBoundedByEmpty(wrong)), 45);
  check(ofPresent(right).s === "x" && ofPresent({}).s === undefined, 16);
  check(throws(() => ofPresent(wrong)), 46);
  check(ofUnion(right).s === "x" && ofUnion({}).s === undefined, 17);
  check(throws(() => ofUnion(wrong)), 47);
  check(ofCopy(right).s === "x" && ofCopy({}).s === undefined, 18);
  check(throws(() => ofCopy(wrong)), 48);
  check(ofChoice(right, false).s === "x" && ofChoice({}, false).s === undefined, 19);
  check(throws(() => ofChoice(wrong, false)), 49);
  check(ofEither(right).s === "x" && ofEither({}).s === undefined, 20);
  check(throws(() => ofEither(wrong)), 50);
  check(ofAnElement(right).s === "x" && ofAnElement({}).s === undefined, 21);
  check(throws(() => ofAnElement(wrong)), 51);
  check(ofAMember(right).s === "x" && ofAMember({}).s === undefined, 22);
  check(throws(() => ofAMember(wrong)), 52);
  check(ofAVariable(right, true).s === "x" && ofAVariable({}, true).s === undefined, 23);
  check(throws(() => ofAVariable(wrong, true)), 53);
  check(ofAChosenMember(right, false).s === "x" && ofAChosenMember({}, false).s === undefined, 24);
  check(throws(() => ofAChosenMember(wrong, false)), 54);
  check(ofAListedMember(right).s === "x" && ofAListedMember({}).s === undefined, 25);
  check(throws(() => ofAListedMember(wrong)), 55);
  check(ofAListedList(right).s === "x" && ofAListedList({}).s === undefined, 26);
  check(throws(() => ofAListedList(wrong)), 56);
  check(ofASpreadMember({ m: right }).s === "x" && ofASpreadMember({ m: {} }).s === undefined, 27);
  check(throws(() => ofASpreadMember({ m: wrong })), 57);
  check(toPartial(right).s === "x" && toPartial({}).s === undefined, 28);
  check(throws(() => toPartial(wrong)), 58);
  check(toBoth(right).s === "x" && toBoth({}).s === undefined, 29);
  check(throws(() => toBoth(wrong)), 59);
  check(ofObject(other).s === undefined, 76);
  check(ofRecord({ s: "x" }).s === "x" && throws(() => ofRecord({ s: 7 })), 77);
  check(ofRest({ a: 1, ...right }).s === "x" && throws(() => ofRest({ a: 1, ...wrong })), 78);
  check(ofIndexes({ 1: 2 }).s === undefined, 79);
  const listed = { 1: 2, s: 7 };
  check(throws(() => ofIndexes(listed)), 70);
  check(ofClass(new Blank()).s === undefined, 71);
  check(throws(() => ofClass(new Named())), 72);
  check(throws(() => ofNumbers({ s: 7 })) && ofNumbers({}).s === undefined, 73);
  check(ofTexts({ s: "y" }).s === "y", 74);
  check(ofChoice(wrong, true).s === undefined, 75);

  check(ofAKey("s", "x").s === "x" && ofAKey("t", 7).s === undefined, 86);
  check(throws(() => ofAKey("s", 7)), 87);
  check(toBoth({ limit: 3, s: "x" }).limit === 3, 80);
  check(throws(() => toBoth({ limit: "3", s: "x" })), 81);
  check(toRecord({ a: 1 })["a"] === 1, 82);
  check(throws(() => toRecord({ a: "1" })), 83);
  check(toChain({ v: 1, next: { next: {} } }).next?.next?.v === undefined, 84);
  check(throws(() => toChain({ v: 1, next: { next: { v: "2" } } })), 85);

  check(ofMember({ items: [{ s: "a" }, {}], by: { limit: 2 } }).items[0].s === "a", 90);
  check(throws(() => ofMember({ items: [{ s: "a" }, { s: 1 }] })), 91);
  check(throws(() => ofMember({ items: [], by: { sort: 1 } })), 92);
  check(ofMap(new Map<string, object>([["k", { s: "m" }]])).get("k")?.s === "m", 93);
  check(throws(() => ofMap(new Map<string, object>([["k", { s: 1 }]]))), 94);
  check(ofBox({ v: { s: "b" } }).v.s === "b", 95);
  check(throws(() => ofBox({ v: { s: 1 } })), 96);

  // A literal written in the cast has the members it lists and no other, so the
  // cast stays TypeScript's, to a function's type too.
  type Handlers = { limit?: number; on?: (n: number) => number };
  const none = {} as Handlers;
  check(none.on === undefined && none.limit === undefined, 100);
  const handlers = {} as Record<string, () => number>;
  handlers["a"] = () => 4;
  check(handlers["a"]() === 4, 101);
  const some = { ...(none.limit === undefined ? { limit: 1 } : {}) } as Handlers;
  check(some.limit === 1, 102);
  const made = (() => ({})) as () => Handlers;
  check(made().on === undefined, 103);
  return failed;
}
