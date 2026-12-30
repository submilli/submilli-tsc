// result: 0
// console: calls: 2
// An instantiation expression of a value that is more than a generic
// function (INT-101): beside values of other types, told apart by the
// value's kind (I-517), one of them `void`, which may hold any value
// (I-520); made non-nullable twice; of an intersection; of an interface
// with methods beside its generic call signature; and of a conditional
// type's value.
function id<T>(x: T): T {
  return x;
}
function pair<A, B>(a: A, b: B): [A, B] {
  return [a, b];
}
interface Gen {
  <T>(x: T): T;
}
interface Tagged {
  <T>(x: T): T;
  twice(n: number): number;
}
type Or<T> = typeof id | T;
type Fn<F> = F extends typeof id ? F : never;

let failures = 0;
function check(name: string, got: string, want: string): void {
  if (got !== want) {
    failures += 1;
    console.log(name + ": " + got + ", not " + want);
  }
}

function beside<F extends typeof id | number>(h: F): string {
  const k = h<number>;
  return typeof k === "number" ? "n" + String(k) : "f" + String(k(3));
}
function ofInterface<F extends Gen | string>(h: F): string {
  const k = h<string>;
  return typeof k === "string" ? k : k("g");
}
function indexed<F extends typeof id, K extends "a" | "b">(h: { a: F | null; b: number }[K]): string {
  const k = h<number>;
  return k === null ? "null" : typeof k;
}
function twoArguments<F extends typeof pair | string>(h: F): string {
  const k = h<number, string>;
  return typeof k === "string" ? k : k(1, "x").join("-");
}
function beyondObjects(h: typeof id | object): string {
  const k = h<number>;
  return typeof k;
}
function ofArray<F extends typeof id | number[]>(h: F): string {
  const k = h<number>;
  return typeof k === "function" ? String(k(8)) : String(k.length);
}
function plain(h: typeof id | { n: number }): string {
  const k = h<number>;
  return typeof k === "function" ? String(k(6)) : String(k.n);
}
function optional<F extends Or<number | undefined>>(h?: F): string {
  const k = h<number>;
  return typeof k;
}
function atTypeParameter<T>(h: Or<T>, x: T): string {
  const k = h<T>;
  return typeof k === "function" ? "f" : String(k === x);
}
let calls = 0;
function next<F>(h: F): F {
  calls += 1;
  return h;
}
function once<F extends Or<number>>(h: F): string {
  const k = (next(h))<number>;
  return typeof k;
}
class Holder<F extends Or<string>> {
  h: F;
  constructor(h: F) {
    this.h = h;
  }
  go(): string {
    const k = this.h<string>;
    return typeof k === "string" ? k : k("z");
  }
}
function passed(k: ((x: number) => number) | number): number {
  return typeof k === "number" ? k : k(8);
}
function asArgument<F extends Or<number>>(h: F): number {
  return passed(h<number>);
}

function five(): number {
  return 5;
}
function narrowedVoid<F extends Or<void>>(h: F): number {
  if (h) {
    const k = h<number>;
    return typeof k === "function" ? k(3) : 2;
  }
  return 0;
}
function wholeVoid(h: Or<void>): string {
  const k = h<number>;
  return typeof k;
}

// (Beside a `void`, an `object` or an unbounded type parameter's value, the
// function may be another than the generic one: it is that function still.)
function beyondVoid<F extends Or<void>>(h: F): string {
  return typeof h<number>;
}
function beyondParameter<T>(h: Or<T>): string {
  const k = h<number>;
  return typeof k === "function" ? "f" : "v";
}
const add = (a: number, b: number): number => a + b;

function boundByPart<F extends typeof id, G extends F & Gen>(h: G): number {
  const k = h<number>;
  return k(6);
}

function twiceNonNull<F extends typeof id | null>(h: NonNullable<NonNullable<F>>): number {
  const k = h<number>;
  return k(4);
}
function intersection<F extends typeof id>(h: F & Gen): number {
  const k = h<number>;
  return k(5);
}
function asBoth<F extends typeof id>(h: F): F & Gen {
  return h;
}
// (No value of `Tagged` can be written in `submilli` mode: compiled alone.)
function withMethods(h: Tagged): number {
  const k = h<number>;
  return k(3);
}
function conditional<F extends typeof id | string>(h: Fn<F> | undefined): string {
  const k = h<number>;
  return k === undefined ? "none" : String(k(2));
}
function extracted<F extends typeof id | string>(h: Extract<F, typeof id>): number {
  const k = h<number>;
  return k(2);
}
function excluded<F extends typeof id | string | number>(h: NonNullable<Exclude<F, string>>): string {
  const k = h<number>;
  return typeof k === "function" ? String(k(2)) : String(k);
}

function main(): number {
  check("beside id", beside(id), "f3");
  check("beside 5", beside(5), "n5");
  check("interface", ofInterface<Gen | string>(id) + ofInterface("s"), "gs");
  check("indexed a", indexed<typeof id, "a">(id), "function");
  check("indexed null", indexed<typeof id, "a">(null), "null");
  check("indexed b", indexed<typeof id, "b">(4), "number");
  check("two", twoArguments(pair) + twoArguments("p"), "1-xp");
  check("objects", beyondObjects(id) + beyondObjects([1]) + beyondObjects(() => 5), "functionobjectfunction");
  check("array", ofArray(id) + ofArray([1, 2, 3]), "83");
  check("plain", plain(id) + plain({ n: 9 }), "69");
  check("optional", optional(id) + optional(5) + optional(), "functionnumberundefined");
  check("T", atTypeParameter<number>(id, 1) + atTypeParameter<number>(1, 1), "ftrue");
  check("once", once(id) + once(5), "functionnumber");
  check("holder", new Holder(id).go() + new Holder("s").go(), "zs");
  check("argument", String(asArgument(id) + asArgument(5)), "13");
  const hidden: () => void = five;
  check("void narrowed", [narrowedVoid(hidden()), narrowedVoid(id), narrowedVoid(undefined)].join(), "2,3,0");
  check("void", wholeVoid(hidden()) + wholeVoid(id) + wholeVoid(undefined), "numberfunctionundefined");
  const giveId: () => void = () => id;
  const giveAdd: () => void = () => add;
  check("other functions", [beyondVoid(giveId()), beyondVoid(giveAdd()), beyondObjects(add), beyondParameter(add), beyondParameter(3)].join(), "function,function,function,f,v");
  check("bound by a part", String(boundByPart(asBoth(id))), "6");
  check("twice", String(twiceNonNull<typeof id | null>(id)), "4");
  check("intersection", String(intersection(asBoth(id))), "5");
  check("conditional", conditional<typeof id>(id as Fn<typeof id>) + conditional<string>(undefined), "2none");
  check("extracted", String(extracted<typeof id>(id)), "2");
  check("excluded", excluded<typeof id>(id) + excluded<number>(7), "27");
  console.log("calls: " + String(calls));
  return failures;
}
