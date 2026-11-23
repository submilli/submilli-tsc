// result: 0
// `for…of` over generic values viewed through their bounds, then as their
// parts (INT-022, D-361, D-362): a type parameter intersected with an
// object type, a branded type parameter of strings, a union of
// intersections, a narrowed type parameter, an alias of an intersection, a
// mapped type's value (`Readonly<T>`, `Partial<T>`) by its apparent type,
// an interface brand, a union with a generic member (its members' bounds,
// D-363), a bound that is or holds a generic mapped type (D-364), an
// intersection of a generic part that is no type parameter (D-365); and a head outside the loop of a generic function type written
// as the values' own.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Tagged {
  tag?: 1;
}
type Tag<T> = T & { tag?: 1 };
function sumPart<T extends number[]>(xs: T & { tag?: 1 }): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function spell<S extends string>(s: S & { __b?: 1 }): string {
  let o = "";
  for (const c of s) o += c + ".";
  return o;
}
function joinBoth(xs: (number[] | string[]) & { tag?: 1 }): string {
  let s = "";
  for (const x of xs) s += x;
  return s;
}
function joinEither(xs: (number[] & { a?: 1 }) | string[]): string {
  let s = "";
  for (const x of xs) s += x;
  return s;
}
function sumDefined<T extends number[] | undefined>(xs: T): number {
  let s = 0;
  if (xs !== undefined) for (const x of xs) s += x;
  return s;
}
function sumAlias<T extends number[]>(xs: Tag<T>): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function sumReadonly<T extends number[]>(xs: Readonly<T>): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function sumPartial<T extends number[]>(xs: Partial<T>): number {
  let s = 0;
  for (const x of xs) s += x ?? 0;
  return s;
}
function sumTagged(xs: number[] & Tagged): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function sumBounded<T extends number[] & Tagged>(xs: T): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function id<T>(x: T): T {
  return x;
}
function countEither<T extends number[]>(o: T | string[]): number {
  let s = 0;
  for (const x of o) s++;
  return s;
}
function countText<T extends number[]>(o: T | string): number {
  let s = 0;
  for (const x of o) s++;
  return s;
}
function countMaybe<T extends number[]>(o: T | null): number {
  let s = 0;
  for (const x of o ?? []) s++;
  return s;
}
function countOutside<T extends number[]>(o: T | string[]): number {
  let x: number | string = 0;
  let s = 0;
  for (x of o) s++;
  return s;
}
function sumSets<T extends Set<number>>(o: T | Set<number>): number {
  let s = 0;
  for (const x of o) s += x;
  return s;
}
function sumReadonlyBound<U extends number[], T extends Readonly<U>>(xs: T): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function countMapped<U extends number[]>(xs: Readonly<U> | string[]): number {
  let s = 0;
  for (const x of xs) s++;
  return s;
}
function sumChained<U extends number[], V extends Readonly<U>, T extends V>(xs: T): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function sumKeyed<O extends { a: number[] }, K extends "a">(v: O[K] & { t?: 1 }): number {
  let s = 0;
  for (const x of v) s += x;
  return s;
}
function sumExtracted<T>(v: Extract<T, number[]> & { t?: 1 }): number {
  let s = 0;
  for (const x of v) s += x;
  return s;
}
function shout<S extends string>(v: Uppercase<S> & { t?: 1 }): string {
  let s = "";
  for (const x of v) s += x;
  return s;
}
function main(): number {
  check(sumPart([1, 2]) === 3, 1);
  check(spell("ab") === "a.b.", 2);
  check(joinBoth([1, 2]) + joinBoth(["a"]) === "12a", 3);
  check(joinEither([5]) + joinEither(["b"]) === "5b", 4);
  check(sumDefined([3]) === 3 && sumDefined(undefined) === 0, 5);
  check(sumAlias([4]) === 4, 6);
  check(sumReadonly([1, 2]) === 3 && sumPartial([3]) === 3, 7);
  check(sumTagged([1, 2]) === 3 && sumBounded([3]) === 3, 8);
  let g: <T>(x: T) => T = id;
  let n = 0;
  for (g of [id]) n += g(2);
  check(n === 2, 9);
  check(countEither([1]) + countEither(["a", "b"]) === 3, 10);
  check(countText([1]) + countText("xy") === 3, 11);
  check(countMaybe(null) + countMaybe([1, 2]) === 2, 12);
  check(countOutside(["z"]) === 1, 13);
  check(sumSets(new Set([1, 2])) === 3, 14);
  check(sumReadonlyBound<number[], number[]>([1, 2]) === 3, 15);
  check(countMapped<number[]>([1, 2]) + countMapped<number[]>(["a"]) === 3, 16);
  check(sumChained<number[], number[], number[]>([7]) === 7, 17);
  check(sumKeyed<{ a: number[] }, "a">([1, 2]) === 3, 18);
  check(sumExtracted<number[]>([5]) === 5, 19);
  check(shout<"ab">("AB") === "AB", 20);
  return failed;
}
