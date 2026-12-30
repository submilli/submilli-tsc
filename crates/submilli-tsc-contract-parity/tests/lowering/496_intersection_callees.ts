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
// The back end tests a value viewed through its type parameter's bound
// against the type argument (I-868, row `erased-view-check`), an
// intersection's too since `submilli-engine` 0.6.8.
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
  // (PRF-020, D-933) a variable holding an arrow lacks the optional member
  // of an intersection it would be held at, so the values held at one are
  // declared at its type, each the same arrow.
  const once: ((x: number) => number) & { tag?: 1 } = (x: number): number => x * 2;
  const named: Tagged = (x: number): number => x * 2;
  const twice: ((x: number) => number) & { tag?: 2 } = (x: number): number => x * 2;
  const marked: ((x: number) => number) & { a?: 1 } = (x: number): number => x * 2;
  check(plain(once) === 2, 1);
  check(aliased(named) === 10, 2);
  check(held({ k: named }) === 8, 3);
  check(asserted(named, [named]) === 22, 4);
  check(objectFirst(once) === 14, 5);
  check(generic(<U>(x: U): U => x) === "a", 6);
  check(reduced(double) === 16, 7);
  check(ofObjects({ m: double, a: 1 }) === 18, 8);
  check(ofObjects({ m: once, b: 2 }) === 18, 9);
  const t: Tagged = named;
  check(t.tag === undefined, 10);
  check(bounded(named) === 12, 11);
  check(boundedHeld({ g: twice, a: 1 }) === 8 && boundedHeld({ g: twice, b: 2 }) === 8, 12);
  check(ofUnion({ k: marked, a: 1 }) === 10 && ofUnion({ k: (x: number): number => x, b: 2 }) === 5, 13);
  return failed;
}
