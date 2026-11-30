// result: 0
// Utility views and instantiation forms left of the full lowering
// (INT-100): a member of a generic mapped type of the script, alone, in a
// union with a utility, written in place, required by `-?`, read, called,
// written and in a pattern (I-497); a member of a utility over a type
// parameter of a primitive's bound (I-500); a narrowing by `Array.isArray`
// of a utility over a mixed bound (I-503); a member of a utility the
// checker relates to no view as a whole (I-504); a member of an indexed
// access of a mapped type (I-509); and the instantiation expressions of an
// interface's generic call signature, of a type parameter of a bound that
// may be `null` made non-nullable, of `F & {}` and of an indexed access
// (I-470).
type M<T> = { [K in keyof T]: T[K] };
type Q<T> = { [K in keyof T]-?: T[K] };
type S<T> = { [K in keyof T]: string };
function union<T extends { w: number }>(o: Partial<T> | M<T>): number {
  return o.w ?? 0;
}
function mapped<T extends { w: number; m(): number }>(o: M<T>): number {
  return o.w + o.m();
}
function inPlace<T extends { w: number }>(o: { [K in keyof T]: T[K] }): number {
  return o.w;
}
function required<T extends { w?: number }>(o: Q<T>): number {
  return o.w ?? 5;
}
function strings<T extends { w: number }>(o: S<T>): number {
  return o.w.length;
}
function written<T extends { w: number }>(o: M<T>, d: T["w"]): number {
  o.w = d;
  return o.w;
}
function pattern<T extends { w: number }>(o: M<T>): number {
  const { w } = o;
  return w;
}
function element<T extends number[]>(o: M<T>): number {
  return o[0] + o.length;
}
function stringLength<T extends string>(o: Readonly<T>): number {
  return o.length;
}
function fixed<T extends number>(o: Readonly<T>): string {
  return o.toFixed(1);
}
function upper<T extends string>(o: Required<T>): string {
  return o.toUpperCase();
}
function heldLength<T extends string>(o: Required<T>): number {
  const { length } = o;
  return length ?? 0;
}
function isArray<T extends { length: number } | number[]>(o: Readonly<T>): number {
  return Array.isArray(o) ? o.length * 10 : o.length;
}
function members<T extends { w?: number }>(o: Partial<T & { a: (x: T) => void }>): number {
  const a = o.a;
  return (o.w ?? 0) + (a === undefined ? 1 : 2);
}
type V = { a: number; b: string };
type U<K extends keyof V> = { [P in K]: { v: V[P]; f: (v: V[P]) => number } }[K];
function correlated<K extends keyof V>(rec: U<K>): number {
  return rec.f(rec.v);
}
interface Gen {
  <T>(x: T): T;
}
function id<T>(x: T): T {
  return x;
}
function viaInterface(h: Gen): string {
  const k = h<string>;
  return k("i");
}
function viaBound<F extends Gen>(h: F): string {
  const k = h<string>;
  return k("b");
}
function viaAbsent(h: Gen | undefined): string {
  const k = h<string>;
  return k === undefined ? "u" : k("a");
}
function viaNull<F extends typeof id | null>(h: F): number {
  if (h) {
    const k = h<number>;
    return k(3);
  }
  return 0;
}
function viaIntersection<F extends typeof id>(h: F & {}): number {
  const k = h<number>;
  return k(5);
}
function viaAccess<F extends typeof id, K extends "a">(o: { a: F | null }, k: K): number {
  const n = o[k]<number>;
  return n === null ? 0 : n(6);
}
function viaBoundForms<F extends Gen, G extends Gen | undefined, H extends Gen | null, K extends "a">(
  f: F & {},
  g: NonNullable<G>,
  h: H,
  o: { a: F },
  k: K,
): string {
  const a = f<string>;
  const b = g<string>;
  const c = h<string>;
  const d = o[k]<string>;
  return a("a") + b("b") + (c === null ? "n" : c("c")) + d("d");
}
function viaPresentAccess<F extends typeof id | null, K extends "a">(o: { a: NonNullable<F> }, k: K): number {
  const n = o[k]<number>;
  return n(9);
}
function viaAccessIntersection<F extends typeof id, K extends "a">(h: { a: F }[K] & {}): number {
  const n = h<number>;
  return n(4);
}
function narrowedPattern<T extends { length: number } | number[]>(o: Readonly<T>): number {
  if (Array.isArray(o)) {
    const { length } = o;
    return length;
  }
  return 0;
}
function main(): number {
  if (union({ w: 3 }) !== 3) return 1;
  if (mapped({ w: 3, m: (): number => 4 }) !== 7) return 2;
  if (inPlace({ w: 8 }) !== 8) return 3;
  if (required<{ w?: number }>({ w: 3 }) !== 3) return 4;
  if (strings<{ w: number }>({ w: "abc" }) !== 3) return 5;
  if (written<{ w: number }>({ w: 3 }, 9) !== 9) return 6;
  if (pattern({ w: 4 }) !== 4) return 7;
  if (element([3, 4]) !== 5) return 8;
  if (stringLength("abcd") !== 4) return 9;
  if (fixed(2.25) !== "2.3") return 10;
  if (upper("ab") !== "AB") return 11;
  if (heldLength("abc") !== 3) return 12;
  if (isArray([1, 2]) + isArray({ length: 5 }) !== 25) return 13;
  if (members({ w: 2 }) !== 3) return 14;
  if (correlated<"a">({ v: 2, f: (v: number): number => v + 1 }) !== 3) return 15;
  if (correlated<"b">({ v: "qq", f: (v: string): number => v.length }) !== 2) return 16;
  if (viaInterface(id) + viaBound(id) + viaAbsent(id) + viaAbsent(undefined) !== "ibau") return 17;
  if (viaNull(id) !== 3 || viaNull(null) !== 0) return 18;
  if (viaIntersection(id) !== 5) return 19;
  if (viaAccess({ a: id }, "a") !== 6 || viaAccess({ a: null }, "a") !== 0) return 20;
  if (viaBoundForms(id, id, id, { a: id }, "a") + viaBoundForms(id, id, null, { a: id }, "a") !== "abcdabnd") return 21;
  if (viaPresentAccess<typeof id, "a">({ a: id }, "a") !== 9) return 22;
  if (viaAccessIntersection<typeof id, "a">(id) !== 4) return 24;
  if (narrowedPattern([1, 2, 3]) + narrowedPattern({ length: 5 }) !== 3) return 23;
  return 0;
}
