// result: 0
// An instantiation expression of a generic function value that may be
// `null`, `undefined` or `void` (a type argument of a generic alias: a
// union written with `void` is row `void-position`'s error, PRF-022), or
// of a type parameter's value whose bound is a generic function type, read
// as a value (INT-089, I-414): the value itself where it is absent, as
// JavaScript gives it, and the instance otherwise. (No test
// takes `void` out of a type, rows `void-member-narrowing` and
// `void-object-test`: `ofVoid` tests its value and does not call it.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function ofNull(o: { h: typeof id | null }): number {
  const g = o.h<number>;
  return g === null ? -1 : g(4);
}
type OrId<T> = typeof id | T;
function ofVoid(h: OrId<void>): number {
  const g = h<number>;
  return typeof g === "function" ? 5 : -2;
}
function ofBoth(h: typeof id | null | undefined): number {
  const g = h<number>;
  return g === null ? -1 : g === undefined ? -2 : g(6);
}
function ofParameter<F extends typeof id>(h: F | undefined): number {
  const g = h<number>;
  return g ? g(7) : -3;
}
function ofBound<F extends typeof id>(h: F): number {
  const g = h<number>;
  return g(8);
}
function isNull(h: typeof id | null): boolean {
  const g = h<string>;
  return g === null;
}
function ofNullableBound<F extends typeof id | null>(h: F): string {
  const g = h<number>;
  return g === null ? "n" : String(g(9));
}
function ofLinkedNull<G extends typeof id, F extends G | null>(h: F): number {
  const g = h<number>;
  return g === null ? -1 : g(10);
}
function ofChain<A extends typeof id | null, B extends A | undefined>(h: B): number {
  const g = h<number>;
  return g === null ? -4 : g === undefined ? -5 : g(11);
}
function main(): number {
  check(ofNull({ h: id }) === 4, 1);
  check(ofNull({ h: null }) === -1, 2);
  check(ofVoid(id) === 5, 3);
  check(ofVoid(undefined) === -2, 4);
  check(ofBoth(id) === 6, 5);
  check(ofBoth(null) === -1, 6);
  check(ofBoth(undefined) === -2, 7);
  check(ofParameter(id) === 7, 8);
  check(ofParameter(undefined) === -3, 9);
  check(ofBound(id) === 8, 10);
  check(isNull(null), 11);
  check(!isNull(id), 12);
  check(ofNullableBound(id) === "9", 13);
  check(ofNullableBound(null) === "n", 14);
  check(ofLinkedNull(id) === 10, 15);
  check(ofLinkedNull(null) === -1, 16);
  check(ofChain(id) === 11, 17);
  check(ofChain(null) === -4, 18);
  check(ofChain(undefined) === -5, 19);
  return failed;
}
