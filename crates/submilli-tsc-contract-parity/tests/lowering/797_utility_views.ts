// result: 0
// Members of utility types over a type parameter that INT-088's view did
// not reach (I-462, I-480): `Required<T>` of an optional property (by
// name, by a literal key, in a pattern, over a union bound, over `Partial`),
// `Pick<T, K | "a">` and by a key of a type parameter, a union of
// utilities and of a type parameter, bounds that mix an object with an
// array or a string, nesting past eight aliases, an object rest of a
// utility in an intersection, and utilities over aliases that are none
// (`Exclude`, `Extract`, a conditional or a mapped alias of the script),
// and of unions of type parameters (`Pick<T | U, keyof (T | U)>`, the
// pin's `mappedTypeConstraints.ts`); an element of a utility whose view is
// a union.
interface R {
  w?: number;
  s: string;
}
interface P {
  a: number;
  b: string;
  c: boolean;
}
interface V {
  v: string;
  w: number;
}
interface A {
  k: "a";
  w?: number;
}
interface B {
  k: "b";
  w?: string;
}
function req<T extends R>(o: Required<T>): number | undefined {
  return o.w;
}
function reqKey<T extends R>(o: Required<T>): number | undefined {
  return o["w"];
}
function reqPattern<T extends R>(o: Required<T>): number {
  const { w } = o;
  return w ?? 9;
}
function reqUnion<T extends A | B>(o: Required<T>): string {
  return String(o.w) + o.k;
}
function reqPartial<T extends R>(o: Required<Partial<T>>): string | undefined {
  return o.s;
}
function pick<T extends P, K extends "b">(o: Pick<T, K | "a">): number {
  return o.a;
}
function pickKey<T extends P, K extends keyof T>(o: Pick<T, K>, k: K): T[K] {
  return o[k];
}
function utilities<T extends V, U extends { w: number }>(o: Omit<T, "v"> | Partial<U>): number {
  return o.w ?? 0;
}
function parameterOr<T extends V, U extends V>(o: T | Partial<U>): number {
  return o.w ?? -1;
}
function mixed<T extends { length: number } | number[]>(o: Readonly<T>): number {
  return o.length;
}
function mixedString<T extends { length: number } | string>(o: Readonly<T>): number {
  return o.length;
}
function nested<T extends { w: number }>(
  o: Partial<Readonly<Partial<Readonly<Partial<Readonly<Partial<Readonly<Partial<Readonly<T>>>>>>>>>>,
): number {
  return o.w ?? 0;
}
function rest<T extends object>(o: Readonly<T> & { t: number; u: number }): number {
  const { t, ...r } = o;
  return t + r.u;
}
function overExclude<T extends { w: number } | string>(o: Partial<Exclude<T, string>>): number {
  return o.w ?? 0;
}
function overExtract<T extends { w: number }>(o: Readonly<Extract<T, object>>): number {
  return o.w;
}
function overExcludeRest<T extends { w: number } | string>(o: Partial<Exclude<T, string>>): number {
  const { w = 1, ...r } = o;
  return w;
}
type NotString<T> = T extends string ? never : T;
function overConditional<T extends { w: number }>(o: Partial<NotString<T>>): number {
  return o.w ?? 0;
}
type Same<T> = { [K in keyof T]: T[K] };
function overMapped<T extends { w: number }>(o: Partial<Same<T>>): number {
  return o.w ?? 0;
}
function pickUnion<T extends { a: string; b: string }, U extends { b: string; c: string }>(
  obj: Pick<T | U, keyof (T | U)>,
): string {
  return obj.b;
}
function partialUnion<T extends { a: string }, U extends { a: string }>(obj: Partial<T | U>): string {
  return obj.a ?? "-";
}
// (INT-095's rust review, round 11) An element of a utility over a
// type parameter whose view is a union: read by the union's elements.
function firstOfTuples<T extends [number, string] | [number]>(o: Readonly<T>): number {
  return o[0];
}
function byKeyOfUnion<T extends { a: number; b: string } | { a: number }>(o: Partial<T>, k: "a"): number {
  return o[k] ?? 0;
}
// (Round 13) A write by a key of a utility over a type parameter whose
// view is a union, read back (I-507).
// (PRF-021, D-935) union-member-write: each write is through the value
// held at one object type the union's members are values of (O-25 rejects
// a write through the union); the read back is still the union's. Where
// the base wrote a union of a required member and an optional one, which
// no writable view holds (O-21), the members are both optional
// (`Partial`) or both required (`Required`, or the type parameter of a
// required bound); generic-limits: the tuple's write is through a bound
// of one tuple by a literal index (O-34 rejects the key `0` of a tuple).
function writeByKey<T extends { a: number; b: string } | { a: number }>(o: Partial<T>, k: "a"): number {
  const h: Partial<{ a: number }> = o;
  h[k] = 6;
  return o[k] ?? 0;
}
function writeUnionByKey<T extends { a: number; b: string }, U extends { a: number }>(
  o: Partial<Omit<T, "b">> | Partial<U>,
  k: "a",
): number {
  const h: Partial<{ a: number }> = o;
  h[k] = 4;
  const r = o[k];
  return r ?? 0;
}
function writeParameterOrUtility<T extends { a: number }, U extends { a: number }>(o: T | Required<U>, k: "a"): number {
  const h: { a: number } = o;
  h[k] = 10;
  return o[k];
}
function writeUtilityOrObject<T extends { a: number }>(o: Required<T> | { a: number }, k: "a"): number {
  const h: { a: number } = o;
  h[k] = 16;
  return o[k];
}
function writeUtilities<T extends { a: number }, U extends { a: number }>(o: Partial<T> | Partial<U>, k: "a"): number {
  const h: Partial<{ a: number }> = o;
  h[k] = 2;
  h[k] += 3;
  return o[k] ?? 0;
}
function addOmitOrRequired<T extends { a: number; b: string }, U extends { a: number }>(
  o: Omit<T, "b"> | Required<U>,
  k: "a",
): number {
  const h: { a: number } = o;
  h[k] += 3;
  return o[k];
}
function writeTupleIndex<T extends [number]>(o: Partial<T>): number {
  const h: Partial<[number]> = o;
  h[0] = 5;
  return o[0] ?? 0;
}
function main(): number {
  if (req<R>({ w: 2, s: "x" }) !== 2) return 1;
  if (reqKey<R>({ w: 3, s: "x" }) !== 3) return 2;
  if (reqPattern<R>({ w: 4, s: "x" }) !== 4) return 3;
  if (reqUnion<A>({ k: "a", w: 1 }) !== "1a") return 4;
  if (reqUnion<B>({ k: "b", w: "z" }) !== "zb") return 5;
  if (reqPartial<R>({ w: 1, s: "y" }) !== "y") return 6;
  if (pick<P, "b">({ a: 5, b: "x" }) !== 5) return 7;
  if (pickKey<P, "b">({ b: "q" }, "b") !== "q") return 8;
  if (utilities<V, { w: number }>({ w: 3 }) !== 3) return 9;
  if (utilities<V, { w: number }>({}) !== 0) return 10;
  if (parameterOr<V, V>({ v: "x", w: 6 }) !== 6) return 11;
  if (parameterOr<V, V>({}) !== -1) return 12;
  if (mixed([1, 2]) !== 2 || mixed({ length: 5 }) !== 5) return 13;
  if (mixedString("abc") !== 3 || mixedString({ length: 4 }) !== 4) return 14;
  if (nested({ w: 7 }) !== 7 || nested({}) !== 0) return 15;
  if (rest({ t: 1, u: 2 }) !== 3) return 16;
  if (overExclude<{ w: number }>({ w: 2 }) !== 2 || overExclude<{ w: number }>({}) !== 0) return 17;
  if (overExtract<{ w: number }>({ w: 3 }) !== 3) return 18;
  if (overExcludeRest<{ w: number }>({}) !== 1 || overExcludeRest<{ w: number }>({ w: 4 }) !== 4) return 19;
  if (overConditional<{ w: number }>({ w: 5 }) !== 5) return 20;
  if (overMapped<{ w: number }>({ w: 6 }) !== 6) return 21;
  if (pickUnion<{ a: string; b: string }, { b: string; c: string }>({ b: "x" }) !== "x") return 22;
  if (partialUnion<{ a: string }, { a: string }>({}) !== "-") return 23;
  if (partialUnion<{ a: string }, { a: string }>({ a: "y" }) !== "y") return 24;
  if (firstOfTuples<[number, string]>([4, "x"]) !== 4) return 25;
  if (firstOfTuples<[number]>([5]) !== 5) return 26;
  if (byKeyOfUnion<{ a: number }>({ a: 3 }, "a") !== 3) return 27;
  if (byKeyOfUnion<{ a: number }>({}, "a") !== 0) return 28;
  // (Each written value is declared at the utility it is written
  // through: a value of a required member held at an optional writable
  // one is row `writable-member-invariance`'s error, O-21, PRF-020.)
  const w1: Partial<{ a: number; b: string }> = { a: 1, b: "x" };
  if (writeByKey(w1, "a") !== 6 || w1.a !== 6) return 29;
  const w4: Partial<{ a: number }> = { a: 1 };
  if (writeUnionByKey<{ a: number; b: string }, { a: number }>(w4, "a") !== 4 || w4.a !== 4) return 30;
  const w10 = { a: 1 };
  if (writeParameterOrUtility<{ a: number }, { a: number }>(w10, "a") !== 10 || w10.a !== 10) return 31;
  const w16 = { a: 1 };
  if (writeUtilityOrObject<{ a: number }>(w16, "a") !== 16 || w16.a !== 16) return 32;
  const w7: Partial<{ a: number }> = { a: 1 };
  if (writeUtilities<{ a: number }, { a: number }>(w7, "a") !== 5 || w7.a !== 5) return 33;
  const b1 = { a: 1 };
  if (addOmitOrRequired<{ a: number; b: string }, { a: number }>(b1, "a") !== 4 || b1.a !== 4) return 34;
  const t5: Partial<[number]> = [1];
  if (writeTupleIndex<[number]>(t5) !== 5 || t5[0] !== 5) return 35;
  return 0;
}
