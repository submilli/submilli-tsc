// result: 0
// A field of a generic intersection that its base constraint declares
// (INT-033, I-174): `x.a` of a `T & { extra?: number }` with `T extends {
// a: number }`, through the value's view as its constraint; by a literal
// key and a key that is a name, through an alias, of an interface bound,
// a union's group, and of a generic spread's literal (`{ ...t, b: 1 }`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const K = "a";
interface I { a: number }
type G<T> = T & { extra?: number };
function f<T extends { a: number }>(x: T & { extra?: number }): number { return x.a + x["a"] + x[K]; }
function s<T extends { a: number }>(t: T): number { const o = { ...t, b: 1 }; return o.a + o.b; }
function g<T extends { a: number }>(x: G<T>): number { return x.a; }
function i<T extends I>(x: T & { extra?: number }): number { return x.a; }
function u<T extends { a: number }>(x: (T & { extra?: number }) | { a: string }): string { return String(x.a); }
function d<T extends { a: { b: number } }>(x: T & { extra?: number }): number { return x.a.b; }
function e<T extends { a: number }>(x: T & { extra?: number }): number | undefined { return x.extra; }
function main(): number {
  check(f({ a: 2 }) === 6, 1);
  check(s({ a: 2 }) === 3, 2);
  check(g({ a: 4 }) === 4, 3);
  check(i({ a: 5 }) === 5, 4);
  check(u({ a: "s" }) === "s" && u({ a: 7 }) === "7", 5);
  check(d({ a: { b: 3 } }) === 3, 6);
  check(e({ a: 1, extra: 9 }) === 9, 7);
  return failed;
}
