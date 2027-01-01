// result: 0
// `infer N extends C` in generic signatures (CD-031, INT-079): a
// candidate that is not of the constraint fails the match, a template's
// `infer N extends number` reads a number, and a constraint may name the
// signature's own type parameters, or be the one a type reference implies.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Head<T> = T extends [infer H extends string, ...infer R] ? H : "none";
function head<T>(xs: T, h: Head<T>): Head<T> {
  return h;
}
type Pixels<T> = T extends `${infer N extends number}px` ? N : null;
function pixels<T extends string>(text: T, n: Pixels<T>): Pixels<T> {
  return n;
}
type Field<T, C> = T extends { v: infer V extends C } ? V : undefined;
function field<T, C>(x: T, v: Field<T, C>): Field<T, C> {
  return v;
}
type Id<X extends string> = X;
function named<T>(x: T, v: T extends { v: Id<infer V> } ? V : boolean): T extends { v: Id<infer V> } ? V : boolean {
  return v;
}
class Holder<T> {
  held: Field<T, number>;
  constructor(held: Field<T, number>) {
    this.held = held;
  }
  get(): Field<T, number> {
    return this.held;
  }
}
interface Reader<T> {
  read(x: T): T extends (infer E extends number | string)[] ? E : null;
}
function main(): number {
  check(head<["a", 1]>(["a", 1], "a") === "a", 1);
  check(head<[1, "a"]>([1, "a"], "none") === "none", 2);
  const twelve: 12 = pixels("12px", 12);
  check(twelve + 1 === 13, 3);
  check(pixels("wide", null) === null, 4);
  check(field<{ v: string }, string>({ v: "x" }, "y") === "y", 5);
  check(field<{ v: string }, number>({ v: "x" }, undefined) === undefined, 6);
  check(named<{ v: "k" }>({ v: "k" }, "k") === "k", 7);
  check(named<{ v: number }>({ v: 1 }, true) === true, 8);
  check(new Holder<{ v: number }>(3).get() + 1 === 4, 9);
  check(new Holder<{ v: string }>(undefined).get() === undefined, 10);
  const reader: Reader<number[]> = { read: (xs) => xs.length };
  check(reader.read([1, 2]) === 2, 11);
  return failed;
}
