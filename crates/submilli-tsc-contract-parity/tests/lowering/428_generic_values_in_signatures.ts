// result: 0
// Generic function values in signatures and conversions (INT-038): a
// script function whose parameter or result is of a generic function type
// (called by its declaration), a parameter of one called in the body and
// given a closure that takes the type's type parameters, a value at a
// generic type of the same type parameters by position (bounds too, and
// `typeof`), a plain closure at a generic type, and the conversions of a
// branch, a non-null assertion, `??`, parentheses, a member write and an
// arrow's result to a plain function type, once each, and to an
// optional parameter's.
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
function id2<T>(x: T): T {
  return x;
}
function useId(f: <T>(x: T) => T): number {
  return f(2) + f("ab").length;
}
function make(): <T>(x: T) => T {
  return id;
}
function plain(f: <T>(x: T) => T): (x: number) => number {
  return f;
}
function sized<T extends { size: number }>(x: T): number {
  return x.size;
}
function maybe(g?: (x: number) => number): number {
  return g === undefined ? -1 : g(15);
}
function main(): number {
  check(useId((x) => x) === 4, 1);
  check(useId(<U>(u: U): U => u) === 4, 2);
  check(make()(5) === 5, 3);
  check(plain(id)(6) === 6, 4);
  const bounded: <U extends { size: number }>(x: U) => number = sized;
  check(bounded({ size: 7 }) === 7, 5);
  const same: typeof id = id2;
  check(same<string>("s") === "s", 6);
  const none: <T>() => T | undefined = () => undefined;
  check(none<number>() === undefined, 7);
  const c = failed === 0;
  const branch: (x: number) => number = c ? id : id2;
  check(branch(8) === 8, 8);
  const asserted: (x: number) => number = id!;
  check(asserted(9) === 9, 9);
  const held: <T>(x: T) => T = id;
  const either: (x: number) => number = held ?? id2;
  check(either(10) === 10, 10);
  const inParens: (x: number) => number = (id);
  check(inParens(11) === 11, 11);
  const o: { f: (x: number) => number } = { f: (x) => x + 1 };
  o.f = id;
  check(o.f(12) === 12, 12);
  const mk = (): ((x: number) => number) => id;
  check(mk()(13) === 13, 13);
  let swapped = id;
  swapped = id2;
  check(swapped(14) === 14, 14);
  check(maybe(id) === 15 && maybe() === -1, 15);
  return failed;
}
