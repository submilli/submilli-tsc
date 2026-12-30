// result: 0
// A member of a utility or a mapped type over a type parameter that no
// instance at the bound is a view of (INT-101, I-518): over a primitive's
// bound, whose values are the primitive or an object of its members (an
// empty one where the members are optional), told apart by the value; of a
// key of a type parameter beside known ones, and of the prelude's `Record`,
// by the members TypeScript knows; of a union's generic member whose bound
// is itself such a utility; and of a value `Array.isArray` narrows.
type S<T> = { [K in keyof T]: () => string };
type O<T> = { readonly [K in keyof T]?: T[K] | null };
type Renamed<T> = { [K in keyof T as K]: T[K] };

let failures = 0;
function check(name: string, got: string, want: string): void {
  if (got !== want) {
    failures += 1;
    console.log(name + ": " + got + ", not " + want);
  }
}

function lengthOf<T extends string>(o: Partial<T>): number {
  return o.length ?? 9;
}
function emptyLength<T extends string>(): number {
  const o: Partial<T> = {};
  return o.length ?? 9;
}
function either<T extends string>(t: T, empty: boolean): string {
  const o: Partial<T> = empty ? {} : t;
  const { length } = o;
  return String(length) + (o.charAt?.(1) ?? "none") + String(o["length"]) + String(o[0]);
}
function mappedOptional<T extends number>(o: { [K in keyof T]?: T[K] }): string {
  return o.toFixed === undefined ? "u" : o.toFixed(1);
}
function withNull<T extends string>(o: O<T>): string {
  return String(o.length ?? "none");
}
function ofTwo<T extends string | number>(o: Partial<T>): string {
  return o.toString ? o.toString() : "none";
}
function ofBoolean<T extends boolean>(o: Partial<T>): string {
  return o.toString ? o.toString() : "none";
}
function otherTemplate<T extends number>(o: S<T>): string {
  const { toString } = o;
  return typeof o.toFixed + typeof toString;
}
function calledTemplate<T extends number>(o: S<T>): string {
  return o.toFixed();
}
function renamed<T extends number>(o: Renamed<T>): string {
  return o.toFixed(1);
}
function overStrings<T extends string, U extends { length: number }>(o: Partial<T> | Partial<U>): string {
  return String(o.length ?? 9);
}
// What every object has of `Object` is an empty one's too.
function inherited<T extends string | number>(o: Partial<T>): string {
  const type = o.toString === undefined ? "u" : typeof o.toString;
  return type + typeof o.toString + (o.toString ? o.toString() : "none");
}
function typeOfInherited<T extends string | number>(o: Partial<T>): string {
  return typeof o.toString;
}
function inheritedOfEmpty<T extends string | number>(): string {
  const o: Partial<T> = {};
  return typeOfInherited<T>(o);
}
function inheritedInPlace<T extends string[] | string>(o: { [K in keyof T]?: T[K] }): string {
  return typeof o.toString + String(o.length);
}
function besideObject<T extends number | { w: number }>(o: Renamed<T>): string {
  return typeof o.toString + o.toString();
}
function templateBesideObject<T extends number | { w: number }>(o: S<T>): string {
  return typeof o.toString + o.toString();
}
function optionalChain<T extends string>(o: Partial<T> | undefined): string {
  return o?.toString?.() ?? "none";
}
function arrayInPlace<T extends string[] | string>(o: { [K in keyof T]?: T[K] }): string {
  return Array.isArray(o) ? "a" + String(o.length) : "n";
}

function pickedKey<T extends { w?: number }, K extends "w">(o: Pick<Partial<T & { a: (x: T) => void }>, K | "a">): number {
  return o.a === undefined ? 1 : 2;
}
function recordOf<T extends { a: number; b: number }>(o: Record<Exclude<keyof T, "b"> | "c", string>): string {
  const { a, c } = o;
  o.c = "q";
  return a + c + o.c;
}
function recordByKey<T extends { a: number }>(o: Record<keyof T, string>, k: keyof T): string {
  o[k] = o[k] + "!";
  return o[k] + o.a;
}
function counted<K extends string>(o: Record<K | "c", number>): number {
  o.c++;
  o.c += 2;
  return o.c;
}
function called<K extends string>(o: Record<K | "c", (n: number) => number>): number {
  return o.c(3) + o["c"](4);
}
function optionalRecord<K extends string>(o?: Record<K | "c", number>): string {
  return String(o?.c);
}
function indexSignature<K extends string>(o: Record<string | K, number>): number {
  return (o.foo ?? 0) + (o["bar"] ?? 0);
}
class Store<K extends string> {
  constructor(readonly o: Record<K | "c", number>) {}
  get(): number {
    return this.o.c;
  }
}

function boundOfUtility<U extends { w: number }, K extends "a">(o: Partial<U> | { a: Partial<U> }[K]): number {
  return o.w ?? 0;
}

function narrowedArray<T extends string[] | string>(o: Readonly<T>): string {
  if (Array.isArray(o)) {
    let s = "";
    for (const x of o) s += x;
    return s + String(o[0]) + String(o.length);
  }
  return "s" + String(o.length);
}

function main(): number {
  check("length", String(lengthOf<string>("abc")), "3");
  check("empty", String(emptyLength<string>()), "9");
  check("either value", either("abc", false), "3b3a");
  check("either empty", either("abc", true), "undefinednoneundefinedundefined");
  check("mapped", mappedOptional<number>(3), "3.0");
  check("null", withNull<string>("abcd"), "4");
  check("two", ofTwo<string>("a") + ofTwo<number>(3), "a3");
  check("boolean", ofBoolean<boolean>(true) + ofBoolean<false>(false), "truefalse");
  check("template", otherTemplate<number>(3), "functionfunction");
  check("called template", calledTemplate<number>(3), "3");
  check("renamed", renamed<number>(3), "3.0");
  check("union", overStrings<string, { length: number }>("abc") + overStrings<string, { length: number }>({}), "39");
  check("picked", String(pickedKey({})) + String(pickedKey<{ w?: number }, "w">({ a: (x: { w?: number }): void => {} })), "12");
  check("record", recordOf<{ a: number; b: number }>({ a: "x", c: "y" }), "xyq");
  check("record key", recordByKey<{ a: number }>({ a: "x" }, "a"), "x!x!");
  check("counted", String(counted<"q">({ q: 8, c: 5 })), "8");
  check("called", String(called<"q">({ q: (n) => n, c: (n) => n * 2 })), "14");
  check("optional", optionalRecord<"q">({ q: 8, c: 5 }) + optionalRecord<"q">(), "5undefined");
  check("index", String(indexSignature<"q">({ foo: 1, bar: 2, q: 4 })), "3");
  check("store", String(new Store<"q">({ q: 8, c: 5 }).get()), "5");
  check("bound", String(boundOfUtility<{ w: number }, "a">({ w: 3 })) + String(boundOfUtility<{ w: number }, "a">({})), "30");
  check("array", narrowedArray(["a", "b"]) + narrowedArray("abc"), "aba2s3");
  check("inherited", inherited<string>("a") + inherited<number>(3), "functionfunctionafunctionfunction3");
  check("inherited of empty", inheritedOfEmpty<string>(), "function");
  check("in place", inheritedInPlace<string[]>(["a", "b"]) + inheritedInPlace<string>("xyz"), "function2function3");
  check("beside object", besideObject<number>(3) + besideObject<{ w: number }>({ w: 5 }), "function3function[object Object]");
  check("template beside object", templateBesideObject<number>(3) + templateBesideObject<{ w: number }>({ w: () => "x" }), "function3function[object Object]");
  check("optional chain", optionalChain<string>("a") + optionalChain<string>(undefined), "anone");
  check("array in place", arrayInPlace<string[]>(["a", "b"]) + arrayInPlace<string>("abc"), "a2n");
  return failures;
}
