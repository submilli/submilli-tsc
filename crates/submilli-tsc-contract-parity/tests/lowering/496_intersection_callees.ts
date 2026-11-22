// result: 0
// A value of an intersection of one function type and object types
// (INT-053, I-249): called as its function, a parameter's, an alias's, a
// property's, in parentheses, under `!`, an element's, the object part
// first; a generic intersection whose constraint's one call signature is
// generic (I-254), at the call's type arguments; and a union the contract
// reduces to a type parameter (I-253), through its bound; a type
// parameter bounded by such an intersection, by name, as a property and in
// a union's groups; a union of objects whose property is such an
// intersection or a function type.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Tagged = ((x: number) => number) & { tag?: string };
interface Holder {
  k: Tagged;
}
function plain(k: ((x: number) => number) & { tag?: 1 }): number {
  return k(1);
}
function aliased(k: Tagged): number {
  return k(2) + (k)(3);
}
function held(h: Holder): number {
  return h.k(4);
}
function asserted(k: Tagged | undefined, xs: Tagged[]): number {
  return k!(5) + xs[0]!(6);
}
function objectFirst(k: { tag?: 1 } & ((x: number) => number)): number {
  return k(7);
}
function generic<F extends (<U>(x: U) => U) & { tag?: 1 }>(g: F & {}): string {
  return g("a");
}
function reduced<F extends (x: number) => number>(g: F | (F & { tag?: 1 })): number {
  return g(8);
}
function ofObjects<F extends (x: number) => number>(
  o: { m: F; a: 1 } | { m: F & { tag?: 1 }; b: 2 },
): number {
  return o.m(9);
}
function bounded<F extends Tagged>(g: F): number {
  return g(1) + (g)(2) + g!(3);
}
function boundedHeld<F extends ((x: number) => number) & { tag?: 2 }>(
  o: { g: F; a: 1 } | { g: F; b: 2 },
): number {
  return o.g(4);
}
type A = { k: ((x: number) => number) & { a?: 1 }; a: 1 };
type B = { k: (x: number) => number; b: 2 };
function ofUnion(o: A | B): number {
  return o.k(5);
}
function main(): number {
  const double = (x: number): number => x * 2;
  check(plain(double) === 2, 1);
  check(aliased(double) === 10, 2);
  check(held({ k: double }) === 8, 3);
  check(asserted(double, [double]) === 22, 4);
  check(objectFirst(double) === 14, 5);
  check(generic(<U>(x: U): U => x) === "a", 6);
  check(reduced(double) === 16, 7);
  check(ofObjects({ m: double, a: 1 }) === 18, 8);
  check(ofObjects({ m: double, b: 2 }) === 18, 9);
  const t: Tagged = double;
  check(t.tag === undefined, 10);
  check(bounded(double) === 12, 11);
  check(boundedHeld({ g: double, a: 1 }) === 8 && boundedHeld({ g: double, b: 2 }) === 8, 12);
  check(ofUnion({ k: double, a: 1 }) === 10 && ofUnion({ k: (x: number): number => x, b: 2 }) === 5, 13);
  return failed;
}
